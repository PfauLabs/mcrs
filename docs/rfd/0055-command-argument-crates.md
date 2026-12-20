# RFD 55: Command arguments by capability

- Authors: andreypfau
- State: prediscussion
- Labels: crate, command
- Amended by: RFD 63 (section "No crate for the entity selector": the text crate is a second user, and `mcrs_minecraft_selector` holds the selector parse in layer 2)

This RFD gives the redesign of `mcrs_minecraft_command_argument_vanilla` and
`mcrs_minecraft_command_argument`. The first crate hides 11 files in two subdirectories of
`src/`. RFD 51 calls that an evasion. The audit of #1263 asks whether the entity selector is a
capability of its own, and it asks for `client.rs` to leave the crate. This RFD measures the
users of each part and finds no witness for a selector crate. Thus it proposes a redesign that
makes no new crate. It also gives the reason of RFD 51 for each crate that stays, and the path
of migration. Read it before you add an argument to the two crates, or before you move code
between them.

The maintainer has made no determination on this RFD. The author proposes each choice from
the facts in section "What is known". Names of crates drop the prefix `mcrs_minecraft_`.

## Problem

`command_argument_vanilla` has 13 entries in `src/`. Two of them are directories: `block/`
holds 2 files and `entity/` holds 9 files. Determination 4 of RFD 51 refuses a subdirectory of
`src/`. The lint `wide-directory` counts each directory apart, so the check of the commit passes
today. A flat `src/` holds 20 entries, five more than the limit.

A merge of the two crates gives 27 entries in a flat `src/`. Determination 11 of RFD 51 says
that the design of both crates is then wrong. The code must be cut again by capability, and
each crate must have a reason from the table of RFD 51.

The audit names two items:

- The entity selector can be a crate of its own, if a witness exists.
- `client.rs` holds the command tree of the client. No server crate calls it, but each server
  crate that takes the argument set compiles it.

## What is known

The author measured these facts at commit `514b949555` on the host `aarch64-apple-darwin`.
"The stand-alone tree" is the command of RFD 51, section "The checks":
`cargo tree --locked --config 'resolver.feature-unification="selected"' -p <crate> -e normal --prefix none`.
The `cargo` commands ran with `CARGO_BUILD_RUSTC_WORKSPACE_WRAPPER=` and `RUSTC_WRAPPER=`,
because the wrapper of the workspace needs the lint driver.

| Fact | Value | Command |
|---|---|---|
| entries of `command_argument/src` | 8 | `ls crates/rules/command/mcrs_minecraft_command_argument/src \| wc -l` |
| entries of `command_argument_vanilla/src` | 13 | the same for the vanilla crate |
| files in `src/block/` and `src/entity/` | 2 and 9 | `ls src/block src/entity` |
| entries of a flat `command_argument_vanilla/src` | 20 | the 9 top-level files, plus 2 and 9; `block.rs` and `entity.rs` hold only `mod` lines and re-exports, so they go |
| entries of a flat merge of the two crates | 27 | 8 + 20, less one `lib.rs` |
| findings of the lint on the vanilla crate | none | `deslop-please mcrs_minecraft_command_argument_vanilla --lang rust` |
| production crates whose tree holds the vanilla crate | 21 | `cargo tree --workspace -i mcrs_minecraft_command_argument_vanilla -e normal --prefix none`, filtered as in RFD 51 |
| production crates that hold `command_argument` and not the vanilla crate | 1: `command_registry` | the comparison of RFD 51, section "What is known" |
| packages in the stand-alone tree of `command_argument` | 56 | the stand-alone tree, `cut -d' ' -f1 \| sort -u \| wc -l` |
| packages in the stand-alone tree of `command_argument_vanilla` | 98 | the same |
| packages that the vanilla crate adds over the tree of `command_registry` | 3: the vanilla crate, `command_coordinate`, `nbt_path` | `comm -13` of the two stand-alone trees |
| packages that `nbt_path` adds over the tree of `command_argument` | 1: `nbt_path` | the same |
| packages that `chat_client` gains from `command_tree`, `keys` and `resource` | 0 | its stand-alone tree already holds the three |
| `cfg` on a target, and `unsafe`, in the two crates | none | `rg -n "cfg\(\|unsafe" src` gives only two `cfg(test)` modules |

The audit of #1263 gives 22 entries for the pair, and 31 for a flat vanilla crate. These counts
do not match the commands above. The author did not find the cause of the difference. This RFD
uses the measured counts.

### The users of each public item

The search of the `use` lines is
`rg -oUN "mcrs_minecraft_command_argument_vanilla::(\{[^}]*\}|[A-Za-z_]+)" crates examples tools`,
without the crate itself. The same search with `mcrs_minecraft_command_argument` gives the
second table. No crate of `examples/` uses either crate.

| Crate | Items of `command_argument_vanilla` that its `src/` uses |
|---|---|
| `vanilla_command` | `EntityArgument`, `Candidate`, `EntityBounds`, `SelectorKind`, `Target`; `BlockStateArgument`, `BlockPredicateArgument`; `NbtCompoundArgument`, `NbtPathArgument`, `NbtPathValue`; `LootArgument`; `VanillaArgument` |
| `vanilla_command_set` | `VanillaArgument`, `ArgumentError`, `BlockLookup`, `LootValue` |
| `vanilla_server_state` | `SuggestedArgument` |
| `client_chat` | `BlockLookup`, `ClientGraph`, `client_tree` |
| `chat_client` | `VanillaLookup`, `ArgumentError`, `CommandSyntaxError`, `ClientGraph` |

The tests of `server` and of `chat_client` also use `ClientGraph` and `client_tree`.
`VanillaGraph` has no user.

| Crate | Items of `command_argument` that its `src/` uses |
|---|---|
| `command_registry` | `ResourceOrTag` |
| `vanilla_access` | `PlayerNameArgument` |
| `vanilla_worldgen_noise` | `ResourceOrTag`, `ResourceOrTagArgument` |
| `vanilla_server_state` | `TimeArgument`, `TimeMarkerArgument`, `TimelineArgument`, `ResourceArgument` |
| `vanilla_command` | `ResourceArgument`, `EntityAnchorArgument`, `DimensionArgument`, `HeightmapArgument`, `ResourceOrTag`, `GameModeArgument` |
| `vanilla_command_set`, `client_chat` | `TimeLookup` |

`vanilla_access`, `vanilla_worldgen_noise` and `vanilla_server_state` use few items. But the
stand-alone tree of each one holds the vanilla crate through `vanilla_command_set`.

### The entity selector

- Only `vanilla_command` uses an item of the selector. That crate also uses the block, NBT and
  loot arguments and `VanillaArgument`.
- `VanillaArgument::Entity` and `ArgumentError::Entity` hold selector types. Thus the rest
  depends on the selector, and the test of RFD 51 is the opposite one. A witness must build with
  the selector and without the rest. No production crate and no profile row does.
- The selector uses `entity_type_key`, `value_provider`, `trig`, `game_mode`, `snbt`, `glam`
  and `uuid`. `value_provider` brings `registries` and `datapack`. The block arguments take the
  same packages through `block`, and they add `molang` and `voxel_shape`. No profile of RFD 51
  refuses one of these packages.
- The selector and the block arguments share the private module `pair_list.rs`. Determination
  18 of RFD 15 keeps that reader in its one user crate.
- RFD 29 (published) already says this: "The selector has one user today. A real second user is
  a witness for a selector crate." `gh issue list --search selector` finds no issue that plans
  such a user.

### `client.rs`

`client.rs` builds a `ClientGraph` from the nodes of the commands packet. It calls
`VanillaArgument::from_wire` and `VanillaArgument::registry`, which are `pub(crate)`. Its users
are `client_chat` (layer 5, with Bevy) and `chat_client` (layer 4, without Bevy). Also,
`command_input.rs` of `chat_client` uses `ClientGraph`. A crate of layer 4 cannot depend on
`client_chat`. Thus `chat_client` is the lowest crate that owns the concept. Its description
already names "client-side command suggestions".

## Proposal

Proposed. No crate is added and no crate is removed.

| Crate | Layer | Capability | `ls src` today | Predicted `ls src` |
|---|---|---|---|---|
| `mcrs_minecraft_command_argument` | 4, Rules | the arguments that read text, a registry name, a time, NBT or a loot definition, and that read no block table and no entity type | 8 | 12 |
| `mcrs_minecraft_command_argument_vanilla` | 4, Rules | the block arguments, the entity selector, and the vanilla argument set with its errors, its lookup and its parsers on the wire | 13 (20 flat) | 15 |
| `mcrs_minecraft_chat_client` | 4, Rules | as today, plus the client command tree | 11 | 12 |

### The files of each crate

Proposed:

- `command_argument`: the 8 files of today, plus `suggested_argument`,
  `nbt_compound_argument`, `nbt_path_argument` and `loot_argument` from the vanilla crate. None
  of the four names a block table, an entity type or a file of the vanilla crate. Their
  dependencies are already in the stand-alone tree of `command_argument`, except `nbt_path`.
- `command_argument_vanilla`, flat: `lib`, `error`, `vanilla_argument`, `pair_list`,
  `block_argument`, `block_error`, `entity_argument`, `entity_error`, `selector`, `search`,
  `state`, `options`, `option_key`, `list_option` and `invertible`. `entity/error.rs` becomes
  `entity_error.rs`, and `block/error.rs` becomes `block_error.rs`. Each file has the name of
  its type, because `src/` already holds `error.rs` for `ArgumentError`.
- `chat_client`: `client.rs` becomes `client_tree.rs`.

### The public surface

Proposed. No re-export stays at an old path.

- `ClientArgument`, `ClientGraph`, `ClientSuggestions`, `TreeError` and `client_tree` move to
  `mcrs_minecraft_chat_client`.
- `SuggestedArgument`, `NbtCompoundArgument`, `NbtCompoundText`, `NbtPathArgument`,
  `NbtPathValue`, `LootArgument`, `LootError`, `LootText` and `LootValue` move to
  `mcrs_minecraft_command_argument`.
- `VanillaArgument::from_wire` and `VanillaArgument::registry` become `pub`. `from_wire` is the
  inverse of `WireArgument::wire`, and `registry` names the registry that an argument reads.
- `VanillaGraph` is deleted. It has no user.

### The count

The count of 15 comes from the capability line, not from a target. No step merges a file. The
four moves follow the sentence in the table above. When a reviewer refuses one of them, the
vanilla crate has 16 entries or more, and step 6 of "The redesign" applies. The crate has no room
for a new file. Section "What would reopen this" names that case.

## The reason for each crate

Each crate already exists. RFD 51 asks for a reason for each cut that stays, as determination
11 says for a pair above 15 entries.

### The cut between `command_argument` and `command_argument_vanilla`

- **A user takes a capability without the rest.** `command_registry` is a production crate. Its
  stand-alone tree holds `command_argument` and does not hold the vanilla crate. Its
  capability: the host lends it to the commands, and it resolves a resource or a tag that a
  command reads to registry ids. It uses `ResourceOrTag` only.
- This witness is weak. The vanilla crate adds 3 packages over its tree, and no profile refuses
  them. The reason of the table does not ask for a refused cost. Open question 1 asks the
  maintainer whether this witness is enough.
- No other reason holds. No profile refuses a dependency of the vanilla crate. Both crates build
  for the same targets, and neither holds `unsafe`.

### No crate for the entity selector

Proposed: no selector crate. Each row of the table of RFD 51 fails.

| Reason | Result |
|---|---|
| A user takes a capability without the rest | No user. Only `vanilla_command` uses the selector, and it takes the rest. |
| The cut keeps a dependency out of a user | No user to keep it out of. No profile refuses a package of the rest. |
| The code builds for a target that the rest does not | No. No `cfg` on a target. |
| A user replaces or removes the implementation | No user or planned user. |
| `unsafe` or a foreign interface | None. |
| A measured gain in compile time | Not measured. The selector is 1,549 lines of 5,428 in the crate. |
| The direction of the layers | Both parts are in layer 4 and use no Bevy. |
| Several crates share a contract | The set and `vanilla_command` would use it. But each user takes the selector with the set, so the cut keeps its coupling (RFD 51, section "Terms"). |
| A cycle of `registry_catalog` | None. |

A selector crate also makes `pair_list` public. That is the merge signal "The cut makes internal
items of one crate public for the other".

### `client.rs` into `chat_client`

This move makes no crate. It is step 4 of "The redesign": "Move code to the crate that owns its
concept". The client command tree is a concept of the command input of the client. Its two
production users are client crates. `chat_client` is the lowest of them, and the layer rule
puts code without Bevy into it, not into `client_chat`. After the move, no server crate compiles
the client tree.

The cost is the "Encapsulation" factor of RFD 51. Two methods of `VanillaArgument` become
public.

## Migration

Proposed. Each step is one commit. Each commit runs the checks of `AGENTS.md`, and the check of
15 entries passes after each commit. Thus the moves out come before the flat layout. The body of
the pull request lists each public path that moves, for users outside the repository.

1. Delete `VanillaGraph`.
2. Move `client.rs` to `chat_client` as `client_tree.rs`. Make `from_wire` and `registry` public.
   `chat_client` names `command_tree`, `keys` and `resource` as normal dependencies. Move the two
   tests of the client tree from `tests/it/tree.rs` of the vanilla crate to `tests/it` of
   `chat_client`. Change the imports of `client_chat` (`chat.rs`, `chat_packets.rs`), of
   `chat_client` and of the test of `server`. `server` names `chat_client` as a dev-dependency in
   place of the vanilla crate. The vanilla crate then has 12 top-level entries.
3. Move `suggested_argument`, `nbt_compound_argument`, `nbt_path_argument` and `loot_argument` to
   `command_argument`. `command_argument` names `nbt_path`, `nbt`, `snbt` and `loot`. The lib of
   `command_argument` has `test = false`. Thus the `cfg(test)` module of `loot_argument.rs` moves
   to `tests/it/loot.rs`, and the move checks that it names only public items. Change the imports
   of `vanilla_command` (`data.rs`, `execute.rs`, `summon.rs`), of `vanilla_command_set`
   (`loot_check.rs`), of `vanilla_server_state` (`tick.rs`), and of `vanilla_argument.rs` and
   `error.rs` of the vanilla crate. The vanilla crate then has 8 top-level entries.
4. Make `src/` of the vanilla crate flat, as section "The files of each crate" says. Delete
   `block.rs` and `entity.rs`, and `lib.rs` takes their `mod` lines and re-exports. The crate
   then has 15 entries.
5. Write the new `description` of the three manifests and the three lines of `docs/crates.md`.
   Write the notes of section "Supersedes and amends".

After step 5, run `ls src | wc -l` for the three crates. Also run the stand-alone tree of
`command_argument` and of `chat_client`. The predicted counts are 12, 15 and 12 entries, 57
packages for `command_argument`, and no new package for `chat_client`.

## Supersedes and amends

This RFD supersedes no RFD. Step 5 adds a dated note to each RFD below and does not change its
text.

- **RFD 51, section "The crates that exist".** The audit finding of the vanilla crate, two
  subdirectories of `src/`, closes. The note gives the counts after the change.
- **RFD 29, section "What would reopen this".** The condition "a real user of the selector that
  is not `vanilla_command`" was checked again at `514b949555`. It does not hold. The selector
  stays in the vanilla crate.
- **RFD 15, determination 18.** `pair_list.rs` stays a private module of its one user crate.
  RFD 15 is in discussion, so step 5 corrects one line of its text: the tests of the client tree
  are now in `chat_client`.

## Options not chosen

- **A crate for the entity selector.** It has no witness, as the table above shows. It makes
  `pair_list` public. RFD 29 refuses it until a second user exists.
- **A crate for the block arguments and the selector, apart from the set.** No witness either.
  `vanilla_command` is the only user of both, and it takes the set.
- **A merge of the two crates.** It gives 27 entries. Determination 11 of RFD 51 then asks for a
  new cut. Also, `command_registry` is a witness for the cut of today.
- **Keep the subdirectories.** Determination 4 of RFD 51 calls them an evasion.
- **`client.rs` into `client_chat`.** `client_chat` is a Bevy crate of layer 5. `chat_client`
  uses `ClientGraph`, and a crate of layer 4 cannot depend on a crate of layer 5.
- **`client.rs` stays.** The vanilla crate then has 16 entries, and each server crate compiles
  a tree that only a client reads.
- **`pair_list` into `mcrs_command_reader` or into `mcrs_minecraft_command`.** Determination 18
  of RFD 15 keeps it in its one user crate.
- **Move only the NBT arguments, not the loot argument.** No sentence of capability holds for
  that line. The loot argument reads a registry name and NBT, as the others in
  `command_argument` do.
- **Merge files of the selector, such as `invertible` into `state`, or `option_key` and
  `list_option` into `options`.** The count does not need it. A merge for the count is an
  evasion. Open question 3 asks about `invertible` for cohesion alone.
- **An exception for 20 entries.** Steps 2 to 4 of "The redesign" give a design within the
  limit, so step 6 does not apply.

## Risks

- A reviewer can call step 3 a move for the count. The defence is the sentence of capability.
  The four files name no block table, no entity type and no file of the vanilla crate.
- The vanilla crate holds exactly 15 entries. A new argument family that reads a game table is a
  16th entry, and the redesign starts again.
- Public paths move without a re-export. Users outside the repository change their imports. The
  body of the pull request lists each path.
- The test of `server` takes a client crate as a dev-dependency. A dev-dependency is not a
  witness, and it does not enter a production tree.
- The tests of the loot argument move from `src/` to `tests/it`. If a test names a private
  item, step 3 must change the test, not widen the API (RFD 51, "No API that is wider only for a
  test").

## Out of scope

- The `cfg(test)` module of `vanilla_argument.rs` stays in `src/`. It reads `parser_id` and
  `ASK_SERVER`, which are private. A later change can move it to `tests/it`.
- `impl Criteria` is in `search.rs`, and `Criteria` is in `selector.rs`. The rule "An impl stays
  with its type" of RFD 51 asks for a fix. The fix is one block, and it changes no count. It
  waits for a change that touches the selector.
- A merge of `command_registry` into another crate.

## Open questions

1. **Is `command_registry` enough of a witness for the cut between the two crates?**
   Recommended answer: yes. It is a production crate whose stand-alone tree holds
   `command_argument` and not the set, as RFD 51 defines a witness. If the answer is no, the
   two crates merge into 26 entries. Determination 11 then asks for a new cut, and no other
   witness exists. Thus the case goes to step 6 of "The redesign".
2. **Where does `SuggestedArgument` go?** Recommended answer: `command_argument`. Its one user
   wraps `TimeArgument` of that crate. `mcrs_command_reader` is a crate `mcrs_*`, and
   `AGENTS.md` keeps such a crate for a concept that is proven generic.
3. **Does `Invertible` fold into `state.rs`, with `read_negation` into `options.rs`?**
   Recommended answer: no, not in this change. The count does not need it, and `AGENTS.md`
   refuses a cleanup outside the item.
4. **Does a profile need a selector without the block arguments?** Recommended answer: no. No
   issue plans such a user, and only the maintainer adds a profile.

## What would reopen this

- A production crate or a profile row that takes the entity selector without the argument set.
- A 16th entry in `command_argument_vanilla`.
- A crate that takes `command_argument` and refuses a package that the set adds.
- A server crate that calls the client command tree.

## Objections

The review pass of RFD 1 has not run. A second reader that did not write this RFD reads it before
the state changes to discussion. Its objections go here.

## References

- RFD 1: Requests for Discussion. `docs/rfd/0001-requests-for-discussion.md`.
- RFD 2: Mission, principles and values, principle "Architecture before metrics".
- RFD 15: The command crates. `docs/rfd/0015-command-crate-split.md`, determination 18.
- RFD 29: Cut the vanilla commands into three crates. `docs/rfd/0029-vanilla-command-cut.md`.
- RFD 51: Crate boundaries by capability. `docs/rfd/0051-crate-boundaries.md`.
- RFD 53: Network crates by capability. `docs/rfd/0053-network-crates.md`.
- #1263.
- `crates/profiles.json`, `docs/crates.md`.

## Status

2026-12-13: first text. The author measured the facts at commit `514b949555`. The state is
prediscussion. The maintainer has made no determination.
