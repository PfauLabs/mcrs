# RFD 54: Test support of the client jar

- Authors: andreypfau
- State: prediscussion
- Labels: crate, test, tools

This RFD moves the test support of `mcrs_minecraft_client_jar` out of `src/`. It also moves the similar test support of `gui_primitives` and `client_local_server`. It gives the home of each set, the reason for each new crate with its evidence, and the path of migration. Read it before you add a function for tests to a library crate, or before you add a feature `test-support`.

The maintainer has made no determination on this RFD. The text marks each choice "Proposed". The author proposes each choice from the facts in section "What is known". Names of crates that exist today drop the prefix `mcrs_minecraft_`. The new crates have their full names.

Superseded in part: the data pack is no longer extracted. `client_jar::vanilla_dir` and `worldgen_fixtures::vanilla_dir` are deleted. The test support of `client_jar` is `installed_vanilla`, `vanilla_file` and `vanilla_files`, which read the jar in place. Where this RFD names `vanilla_dir`, read these three functions. `assert_vanilla_round_trip` is deleted too. One test of `registry_fixtures` compares the instrument and the trim files with their written form.

## Terms

This RFD uses each of these words with one meaning only. The other terms have the meanings of RFD 51, section "Terms".

- **Test support** is code that only tests, the tests of examples and the tests of tools call. It sits in `src/` of a library crate behind a feature `test-support`.
- **A test caller** is a file under `tests/`, or a test module in `src/` under `#[cfg(test)]`, that names an item of test support.
- **A fixture crate** is a crate whose only purpose is to give items to test callers. `AGENTS.md` puts fixture crates in `tools/`. `tools/fixtures/` holds 11 today.

## Problem

RFD 51 keeps determination 19 of RFD 14: "A test scene or a fixture in `src/` leaves `src/`. It moves to the `tests/` directory of its crate when one crate uses it. Otherwise it moves to the canonical fixtures crate that `docs/crates.md` names." RFD 51 gives the reason: test code is not library code.

Three library crates do not obey this rule.

- `client_jar` (`crates/data/registry/`) locates, downloads and unpacks the client jar. Three of its modules are test support: `test_data_error`, `vanilla_dir` and `vanilla_round_trip`. The gate of each one is `#[cfg(all(feature = "test-support", not(target_family = "wasm")))]`.
- `gui_primitives` (`crates/render/gui/`) holds the draw primitives of the GUI. Two of its modules are test support: `gui_test_app` and `gui_test_assets`. They have the same gate. The feature adds five optional dependencies to a production manifest. One of them is the fixture crate `registry_fixtures`. The feature also turns on `resource_set/test-support`.
- `client_local_server` (`crates/app/client/`) holds the integrated server of the client. One module is test support: `test_support`, behind `#[cfg(feature = "test-support")]`. The feature adds 11 optional dependencies to a production manifest. The feature also changes a production system. The system `open_local_world` takes a parameter behind the feature. Behind the feature, it also wraps the build of the server app in a tap. The tap sends each serverbound creative-slot packet that the server receives back to the test. Thus a test hook lives in a production system.

The feature hides three more defects:

- `registries` and the tool `update` turn on `client_jar/test-support` and use no item of it. `update` does this in `[dependencies]`.
- `client_sky` calls `client_jar::vanilla_dir` in its test modules, and its manifest does not ask for the feature. The feature comes from its dev-dependency on `registry_fixtures`. A change in `registry_fixtures` breaks the tests of `client_sky`.
- Two functions have the name `vanilla_dir`. `client_jar::vanilla_dir` returns a `Result`. `worldgen_fixtures::vanilla_dir` calls it and panics on an error. 26 files call the first one, and 9 files call the second one. `AGENTS.md` asks for one way to do one thing.

## What is known

The author measured these facts at commit `514b949555`. "The stand-alone tree" is the command of RFD 51, section "The checks", with `resolver.feature-unification="selected"` and `--offline`. The trees ran with `CARGO_BUILD_RUSTC_WORKSPACE_WRAPPER=` and `RUSTC_WRAPPER=`, because the lint driver was not built. A package count is `cut -d' ' -f1,2 | sort -u | wc -l` over that tree.

| Fact | Value | Command |
|---|---|---|
| entries of `client_jar/src` | 15, with three files that are not Rust | `ls crates/data/registry/mcrs_minecraft_client_jar/src \| wc -l` |
| lines of the three modules of test support | 83: 16, 15 and 52 | `wc -l` of the three files |
| manifests that turn on `client_jar/test-support` | 20: 17 in `[dev-dependencies]`, 3 in a section of normal dependencies | `rg -l 'mcrs_minecraft_client_jar[^\n]*test-support' --glob Cargo.toml .` |
| the three manifests with a normal dependency | `registry_fixtures` (native target only), `worldgen_fixtures`, the tool `update` | the same, with the section of each line |
| files that name `client_jar::vanilla_dir` | 26 | `rg -lU 'mcrs_minecraft_client_jar::(\{[^}]*\bvanilla_dir\b\|vanilla_dir\b)' crates tools examples tests --glob '*.rs'`, without `client_jar/src` |
| files that name `assert_vanilla_round_trip` | 2: the tests of `instrument` and `trim` | the same search for that name |
| files that name `TestDataError` | 0; a caller sees it only as an error value | the same search for that name |
| packages with a test caller of the three items | 19, with the root package `mcrs` | the same search, by package |
| manifests that turn on the feature and call no item | 2: `registries`, `update` | the manifest list against the search |
| files that name `worldgen_fixtures::vanilla_dir` | 9 | the same search with `mcrs_minecraft_worldgen_fixtures` |
| packages in the stand-alone tree of `client_jar` | 52, with no workspace crate | the stand-alone tree |
| packages in the stand-alone tree of `worldgen_fixtures` | 161; it holds `datapack`, `registries` and `registry_load` | the stand-alone tree, `grep -x` |
| packages in the stand-alone tree of `registry_fixtures` | 225; it holds `datapack`, `registries`, `registry_load`, `instrument` and `trim` | the same |
| packages in the stand-alone tree of `fixtures` | 25; 41 manifests name it | the same; `rg -l '^mcrs_minecraft_fixtures\b' --glob Cargo.toml crates tools examples \| wc -l` |
| entries of `gui_primitives/src` | 8 | `ls` |
| lines of `gui_test_app` and `gui_test_assets` | 129 and 59 | `wc -l` |
| manifests that turn on `gui_primitives/test-support` | 14: 13 test callers and the crate itself | `rg -l 'mcrs_minecraft_gui_primitives[^\n]*test-support' --glob Cargo.toml .` |
| files outside the crate that name the two modules | 35: 30 test modules in `src/`, 5 files under `tests/` | `rg -l 'gui_test_app\|gui_test_assets' crates tools examples --glob '*.rs'`, without `gui_primitives/` |
| packages in the stand-alone tree of `gui_primitives` | 290 by default; 347 with `-F test-support` | the stand-alone tree |
| a test caller in the tree of `gui_primitives` with the feature | none of the 13 | the same, `grep -x` for each name |
| the tree of a dependency of the GUI test support holds `gui_primitives` | no, for `gui_menu`, `gui_screen`, `item_model`, `resource_set`, `registry_fixtures`, `gui_atlas`, `font` | the stand-alone tree of each, `grep -c -x mcrs_minecraft_gui_primitives` |
| lines of `client_local_server/src/test_support.rs` | 245 | `wc -l` |
| files that name `client_local_server::test_support` | 11: 10 tests of `client`, 1 test of the example `inventory_bot_click` | `rg -l 'client_local_server::test_support' crates examples --glob '*.rs'` |
| packages in the stand-alone tree of `client_session_fixtures` | 369 | the stand-alone tree |
| packages that `client_local_world` adds to that tree | 22 | `comm -13` of the two trees |
| crates that depend on `client_session_fixtures` | 3: `client_world`, `client_player`, `client_local_player` | `rg -l '^mcrs_minecraft_client_session_fixtures\b' --glob Cargo.toml crates tools examples` |
| manifests under `crates/` with a normal dependency on a crate of `tools/` | 0 | a loop over the crates of `tools/`, with the section of each line |
| a CI or `xtask` command that names `test-support` | none | `rg -n 'test-support' xtask .config .github` |

How `client_sky` gets the feature, by `cargo tree -p mcrs_minecraft_client_sky -e features -i mcrs_minecraft_client_jar` with the selected unification: `registry_fixtures` turns on `client_jar/test-support`, and `client_sky` takes `registry_fixtures` as a dev-dependency.

### Who calls each set

- **The client jar set.** `vanilla_dir` returns the directory of the installed data pack, and it extracts the data pack once in each process. `assert_vanilla_round_trip` reads each file of one registry, decodes it, encodes it again and compares the two values as JSON. `TestDataError` is the error of both. The module `vanilla_dir` calls `vanilla_data`, a production function of `client_jar`. No module of the set names a crate-private item. The test callers are in `datapack`, `registry_load`, `instrument`, `trim`, `protocol_clientbound`, `engine_registries`, `engine_server`, `server`, `vanilla_worldgen`, `client`, `client_local_server` and `client_sky`, in three examples, in the tool `keys_generator` and in the root package. The fixture crates `registry_fixtures` and `worldgen_fixtures` call `vanilla_dir` in their own `src/`.
- **The GUI set.** `gui_test_app` builds a headless Bevy app with the menu plugins, and it sends taps, clicks and keys. `gui_test_assets` holds the GUI atlas, the item table, the item models, the font and the language of the corpus, each loaded once. Neither module names an item of `gui_primitives`. The test callers are in 13 crates of `crates/render/gui/`, `crates/app/gui/` and `crates/app/`, and in `gui_primitives` itself.
- **The local server set.** The helpers open a local world, wait until the client joins, count the answers of the server, give items over creative-slot packets and read back the slots. They name only public items of other crates. The only exceptions are the tap and the resource `CreativeSlotTap`, which `open_local_world` reads.

### Facts that are known, not measured

- Cargo allows a cycle through a dev-dependency. The crate then compiles two times in the test build, and its types in the two copies are different types. The author did not build such a cycle in this workspace.
- nextest runs each test in its own process. `AGENTS.md` forbids `cargo test`.
- `.config/nextest.toml` runs the example `fetch` of `client_jar` before each test profile. The example stays in `client_jar`.

## Proposal

Proposed. The table gives the home of each set.

| Set | Home | Directory | New crate |
|---|---|---|---|
| `test_data_error`, `vanilla_dir`, `vanilla_round_trip` of `client_jar` | `mcrs_minecraft_client_jar_fixtures` | `tools/fixtures/` | yes |
| `gui_test_app`, `gui_test_assets` of `gui_primitives` | `mcrs_minecraft_gui_fixtures` | `tools/fixtures/` | yes |
| `test_support` of `client_local_server` | `mcrs_minecraft_client_session_fixtures` | `tools/fixtures/` | no |

After the change, no crate of the three has a feature `test-support`. `client` loses its feature `test-support`, because that feature only forwards to `client_local_server`. `tools/fixtures/` then holds 13 crates.

### How determination 19 applies to each set

Each set has more than one test caller crate. Thus the branch "`tests/` of its crate" does not apply. The branch "the canonical fixtures crate that `docs/crates.md` names" applies. For each set, this section checks the fixture crates that exist. It rejects a crate only for a measured cost or a concept that does not match.

**The client jar set.** The set needs only `client_jar`, `serde`, `serde_json` and `thiserror`: a tree of about 52 packages.

- `registry_fixtures` holds the loaded registries and the corpus. Its tree has 225 packages and holds four test callers: `datapack`, `registry_load`, `instrument` and `trim`. None of the four takes `registry_fixtures` today. A move there gives each of the four a dev-dependency cycle. It also adds about 170 packages to the test build of each of the four, and to `keys_generator` and the examples `loot_validate` and `worldgen_preview`. Rejected for this cost.
- `worldgen_fixtures` holds the paths of the corpus and the oracle dumps. Its tree has 161 packages and holds `datapack` and `registry_load`. The same cost applies, and the name says worldgen to the tests of `instrument`, `trim` and the protocol. Rejected.
- `fixtures` is in layer 2. It reads oracle captures by name. A move there gives a layer-2 crate a dependency on a layer-4 crate and its HTTP client. Its 41 dependents then pay for the download stack. The concept is not the same: a recorded capture is not the installed data pack. Rejected.

No fixture crate that exists fits. Thus the set becomes `mcrs_minecraft_client_jar_fixtures`. `registry_fixtures` and `worldgen_fixtures` take it as a normal dependency. The precedent is in code: RFD 43 made `worldgen_corpus_fixtures` to keep a dev-dependency cycle out of the terrain. RFD 43 is in prediscussion, so it is a precedent and not a determination.

**The GUI set.** The set needs the GUI crates, `item_model`, `item_table`, `registry_fixtures` and `resource_set/test-support`.

- `render_fixtures` holds a shader resolver and a GPU device. It depends on `wgpu`, `wesl` and `futures-lite` only. The GUI set uses no GPU. A move there gives each render test that takes `render_fixtures` Bevy, the GUI and the registries. Rejected.
- `client_session_fixtures` holds a client session with a scripted login. Its tree holds the network and the client connection. A move there gives `gui_menu_draw`, `gui_render` and `gui_item_icon` the network stack in their test builds. The concept is not the same: a menu app has no session. Rejected.

No fixture crate that exists fits. Thus the set becomes `mcrs_minecraft_gui_fixtures`. Its tree is about the 347 packages of `gui_primitives` with the feature. It does not depend on `gui_primitives`, and no tree of its dependencies holds `gui_primitives`. Thus `gui_primitives` takes it as a dev-dependency without a cycle, and the self dev-dependency of `gui_primitives` ends.

**The local server set.** `client_session_fixtures` is "a Bevy test session of the client". A session against the local server is the same concept. Its tree already holds the item, slot, stack and protocol crates that the helpers use. The helpers add `client_local_world`, and that adds 22 packages. Its three users, `client_world`, `client_player` and `client_local_player`, pay these 22 packages in their test builds. Thus the set moves there, and no new crate is made.

### The files of each crate

Proposed.

- `mcrs_minecraft_client_jar_fixtures`: `lib`, `test_data_error`, `vanilla_dir` and `vanilla_round_trip`. The code moves without a change. The crate builds on a native target only, as the gate does today.
- `mcrs_minecraft_gui_fixtures`: `lib`, `gui_test_app` and `gui_test_assets`. The code moves without a change.
- `client_session_fixtures` gets two files by concept. `local_world` holds the functions that open a local world, wait, run the round trip and give the connection. `creative_slots` holds the counts of the answers, the tap, the reads of the creative slots and the item helpers. The file names are proposed.

### The tap

Proposed, and not verified by a build. The tap leaves `open_local_world`. The system loses its parameter and its wrapping call.

The tap uses the plugin point that exists: `LocalServerPlugin::extend_server: fn(&mut App)`. A `fn` pointer cannot capture the sender of a channel. Thus `creative_slots` holds one process-wide channel. `record_creative_slots` makes the channel and puts the receiver in a resource of the client app. A public function `forward_creative_slots(&mut App)` adds the observer to the server app. The observer sends each creative slot that the server receives into the channel. A test passes `forward_creative_slots` as `extend_server`, or a named `fn` that calls it and its own hook. The test of creative actions passes `discard_thrown_items` today, so it gets such a named `fn`.

nextest runs each test in its own process, so tests do not share the channel. Open question 3 gives the other options.

### The two functions `vanilla_dir`

Proposed. `mcrs_minecraft_client_jar_fixtures::vanilla_dir`, which returns a `Result`, stays. `worldgen_fixtures::vanilla_dir` is deleted. `corpus_path`, `worldgen_dir` and `templates` of `worldgen_fixtures` call the new crate. The 9 files that call the deleted function call the new crate. Each one handles the error the way the 26 files of today do. `worldgen_fixtures` re-exports nothing.

## The reason for each new crate

RFD 51 asks each new crate for a reason of its table. The table names production users, and a fixture crate has none. The author found no row that fits a fixture crate without a stretch. Thus this section gives the evidence, and open question 1 asks the maintainer to rule on it.

### `mcrs_minecraft_client_jar_fixtures`

- **Determination 19 of RFD 14, kept by RFD 51.** Test code leaves `src/`. The set has 19 test caller packages, so it goes to a fixtures crate, and section "How determination 19 applies to each set" shows that no fixture crate that exists fits.
- **"A feature or a crate" of RFD 51.** It asks for a feature only for derives, trait impls or one function. The set is two functions and an error type. Thus a feature is the wrong form.
- **A cycle and a cost stay out of a test build.** The tree of the new crate holds no test caller. A home in `registry_fixtures` or `worldgen_fixtures` puts four test callers inside the tree of their fixture crate, as section "How determination 19 applies to each set" shows.
- The author does not claim the row "A user takes a capability without the rest". The production users of `client_jar` already take the locator without the test support, because the feature is off by default.

### `mcrs_minecraft_gui_fixtures`

- **Determination 19 of RFD 14.** 13 test caller crates and `gui_primitives` itself call the set.
- **"A feature or a crate" of RFD 51.** The set is an app builder, input helpers and lazy assets: more than one function.
- **A fixture crate leaves a production manifest.** Today `gui_primitives` names `registry_fixtures` in `[dependencies]`. After the move, no library crate names `registry_fixtures` or `worldgen_fixtures` as a normal dependency.
- The two modules name no item of `gui_primitives`. Thus they do not follow the code of that crate, and they are not one concept with it.

## Migration

Proposed. Each step is one commit. Each commit runs the checks of `AGENTS.md`. No re-export stays at an old path. A new crate gets its line in `members` and in `[workspace.dependencies]` of the root `Cargo.toml`, because `members` names each crate of `tools/fixtures/` by its path. The commit of a new crate runs `cargo run -p xtask -- crate-map` and commits `docs/crates.md`.

1. **Remove the requests that call nothing.** `registries` and `update` stop turning on `client_jar/test-support`. `update` keeps its normal dependency on `client_jar`. No item moves.
2. **Cut `mcrs_minecraft_client_jar_fixtures`.** Move the three modules. Delete the six gated lines of `client_jar/src/lib.rs` and the feature `test-support` of `client_jar`. Change the imports of the 28 files. Change the 18 remaining manifests. `registry_fixtures` takes the new crate in its native target section, and `worldgen_fixtures` in `[dependencies]`. Each other manifest takes it in `[dev-dependencies]`. `client_sky` names it directly. After this step, `client_jar/src` holds 12 entries.
3. **Delete `worldgen_fixtures::vanilla_dir`.** Change its 9 callers. This step waits for the answer to open question 2.
4. **Cut `mcrs_minecraft_gui_fixtures`.** Move the two modules. Delete the feature, the five optional dependencies and the self dev-dependency of `gui_primitives`. Change the 14 manifests and the 35 files, and the unit tests of `sprite_draw` and `text_draw` in `gui_primitives`. The new crate turns on `resource_set/test-support`.
5. **Move the local server set to `client_session_fixtures`.** Add `local_world` and `creative_slots`. Replace the tap as section "The tap" says. Delete the parameter and the wrapping call of `open_local_world`, the module, the feature and the 11 optional dependencies of `client_local_server`. Delete the feature `test-support` of `client` and its self dev-dependency. Change the 11 files and the manifests of `client` and `inventory_bot_click`. This step waits for the answer to open question 3.

The evidence after each step:

- After step 2: `rg -n 'test-support' crates/data/registry/mcrs_minecraft_client_jar` gives no line. The stand-alone tree of the new crate holds no workspace crate except `client_jar`. `cargo check -p mcrs_minecraft_client_jar --target wasm32-unknown-unknown` passes.
- After step 4: the stand-alone tree of `gui_primitives` with default features does not change from 290 packages. `rg -n 'registry_fixtures' crates/render/gui/mcrs_minecraft_gui_primitives/Cargo.toml` gives one line, in `[dev-dependencies]` or none.
- After step 5: `rg -n 'feature = "test-support"' crates/app/client/mcrs_minecraft_client_local_server` gives no line. The test of creative actions passes with the tap through `extend_server`.
- After each step: `cargo run -p xtask -- test`, and `cargo nextest run -p <crate>` for each crate whose manifest changed.

## Supersedes and amends

Proposed. This RFD supersedes no RFD. It applies determination 19 of RFD 14, which RFD 51 keeps. It changes no text of a published RFD.

RFD 43 keeps `worldgen_fixtures` in `crates/` because "each is a normal dependency of a library crate". After step 4, no library crate takes `worldgen_fixtures` or `registry_fixtures` as a normal dependency. RFD 43 is in prediscussion. This RFD does not change its text. Section "Out of scope" records the fact.

## Options not chosen

- **Keep the test support in `src/` behind the feature.** Determination 19 refuses it. A module behind `cfg` counts as an entry and hides code from a reader of the crate.
- **Make the three items public API of `client_jar` without a gate.** A process-wide cache of the installed data pack and a test assertion are test code, not library code. They become a commitment to users, which `AGENTS.md` refuses for `pub` items in layers 1 to 5.
- **Put the client jar set in `registry_fixtures` or `worldgen_fixtures`.** Rejected for the cost in section "How determination 19 applies to each set".
- **Put the client jar set in `fixtures`.** Rejected: a layer-4 dependency in a layer-2 crate, and a different concept.
- **Put the GUI set in `render_fixtures` or `client_session_fixtures`.** Rejected: each gives its current users a cost that they do not need.
- **One fixture crate for all three sets.** The three trees are about 52, 347 and 391 packages. A test of `instrument` then pays for the GUI and the client session.
- **A new crate for the local server set.** `client_session_fixtures` fits the concept, and its three users pay 22 packages.
- **Move the GUI set into `tests/` of each caller.** 14 crates then hold 14 copies.
- **Keep the tap as a seam in the production system.** It is a test hook in production code. Open question 3 lists it as an option only with an exception of the maintainer.
- **A stored closure or a trait object for `extend_server`.** `AGENTS.md` allows only a `fn` pointer or an id that the host resolves, and forbids `dyn`.

## Risks

- Step 2 makes `registry_fixtures` and `worldgen_fixtures`, which are in `crates/`, depend on a crate in `tools/`. No manifest under `crates/` does that today outside dev-dependencies. No `xtask` check forbids it. The edge is from one fixture crate to another, and no production crate gets it.
- The new client jar fixture crate builds only on a native target. A wasm build that names it fails. Each wasm test caller of today, if one exists, names it in a native target section, as `registry_fixtures` does.
- The channel of the tap is process-wide. A run under `cargo test` puts more tests in one process and mixes their slots. `AGENTS.md` forbids `cargo test`, and nextest runs one test in each process.
- About 50 manifests and about 75 Rust files change. Most changes are import paths.
- `AGENTS.md` asks for a split of a pull request across more than one crate group. Steps 2, 4 and 5 touch the groups of the registry, the GUI, the client and `tools/`. Open question 5 asks for the split.

## Out of scope

- Test support in five other crates, each behind a feature `test-support` or `any(test, feature = "test-support")`: the inherent functions `corpus` and `shared_corpus` of `resource_set`, which step 4 still needs; `running` of the background writer of `engine_shared`; `BoxRegion` of `worldgen_feature`; `NoMoss` of `worldgen_tree_place`; and the feature of `client`, which step 5 removes. An inherent function of a type cannot move to another crate without a trait. Each needs its own issue.
  Superseded for `resource_set`: the set and the entity pack of the tests are free functions of `mcrs_minecraft_resource_fixtures`, so `resource_set` and `entity_library` have no feature `test-support`. A free function needs no trait, and a production crate does not read its own test data.
- The modules `*_test_app` in `src/` of `gui_container`, `gui_in_world`, `gui_session` and `gui_worlds`. They are behind `#[cfg(test)]` and serve the unit tests of their own crate.
- The move of `registry_fixtures`, `worldgen_fixtures` and `fixtures` to `tools/fixtures/`. After step 4, only fixture crates take the first two as a normal dependency.
- `reencode` and `same_json` of `worldgen_fixtures`. They compare JSON values in memory and do not read a registry of the data pack. The author did not find a duplicate with `assert_vanilla_round_trip`.

## Open questions

1. **Does determination 19, with "A feature or a crate", justify a new fixture crate, or does a fixture crate need a row of the table of RFD 51?** Recommended answer: determination 19 is the reason for a fixture crate when no fixture crate that exists fits. The pull request then shows the evidence of section "How determination 19 applies to each set". Any row of the table names production users, and a fixture crate has none. The proposed rule "no crate for one helper" applies to library crates. The client jar set is two functions and an error type that tests in 19 packages share.
2. **Which `vanilla_dir` stays?** Recommended answer: the form that returns a `Result`. It has 26 callers against 9. A test that wants to skip when the data pack is missing can do so only with the `Result`. The 9 callers then panic with the error text, as the deleted function does.
3. **How does the tap leave the production system?** The options:
   - (a) A process-wide channel in `creative_slots` and the hook `extend_server` that exists. No production code changes, except that the gated lines are deleted.
   - (b) A test of the slots that the server holds, read through the round trip of a chat command. No channel is needed. The test then checks the outcome, not the packet. The author did not check that the server state is visible to the client test.
   - (c) The tap stays in `open_local_world` as an exception that the maintainer grants, in the form of RFD 51, section "An exception".

   Recommended answer: (a). It deletes the test hook from production code and uses the plugin point that exists. A build must verify it before step 5.
4. **Is the edge from `crates/` to `tools/` in step 2 acceptable?** Recommended answer: yes, for an edge between two fixture crates. The alternative is a new fixture crate in `crates/data/registry/`, which `AGENTS.md` does not allow for a new fixture.
5. **One pull request or three?** Recommended answer: three pull requests, one for each set: steps 1 to 3, step 4 and step 5. Each one is a closed migration with no re-export. The RFD lands with the first one, or before it, as the maintainer decides. `AGENTS.md` asks for a published RFD before the first code pull request of a new crate.

## What would reopen this

- A production user that needs `vanilla_dir` or the round-trip check. The item then becomes library code with a reason of RFD 51.
- A fixture crate that exists and whose tree holds no test caller of the client jar set.
- A test runner that puts more than one test in one process, while the tap uses the channel of option (a).
- A test caller of the GUI set that needs a GPU. The set then compares again with `render_fixtures`.

## Objections

The review pass of RFD 1 has not run. A second reader that did not write this RFD reads it before it goes to discussion. Its objections go here.

## References

- RFD 1: Requests for Discussion. `docs/rfd/0001-requests-for-discussion.md`.
- RFD 14: The crate rule and the sub-group directories of a layer, determination 19. `docs/rfd/0014-crate-rule-and-layer-groups.md`.
- RFD 43: The plugins of the world generator, the sub-group `tools/fixtures/`. `docs/rfd/0043-worldgen-generator-plugins.md`.
- RFD 51: Crate boundaries by capability. `docs/rfd/0051-crate-boundaries.md`.
- RFD 53: Network crates by capability, as a model of structure. `docs/rfd/0053-network-crates.md`.
- `AGENTS.md`, sections "Layers", "Working discipline" and "Testing".
- `docs/crates.md`, `.config/nextest.toml`.

## Status

2026-12-13: first text. The author measured the facts at commit `514b949555`. The state is prediscussion. The maintainer has made no determination. Each choice in the text is proposed.
