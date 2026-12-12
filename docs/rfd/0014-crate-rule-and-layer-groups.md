# RFD 14: The crate rule and the sub-group directories of a layer

- Authors: andreypfau
- State: published
- Labels: crate, process
- Superseded by: RFD 51 (`docs/rfd/0051-crate-boundaries.md`)

This RFD is the prerequisite of the crate splits that remove the `wide-directory` findings. It
states one rule for the size and the meaning of a crate. It adds sub-group directories so that
each directory under `crates/` stays small. It gives the order of the RFDs that follow. Read this
RFD before you split a crate, add a crate, or write the RFD of one of the groups A to I.

This RFD holds no cut of a crate. Each group RFD holds the cuts of its crates.

The maintainer stated the rule, refused each exception to it, and approved the crate map. On
2026-12-06 the maintainer also accepted the sub-group directories and settled the open questions.
Later on the same day the maintainer made the meaning test strict and decided the placement
rules. A third determination the same day settled the witness, placement and leaf rules. A
determination from RFD 22 settled the crates of `tools/` as witnesses. Section "Determination"
lists these points. The text marks each other detail as
"proposed". The author read the facts on the branch `deslop` at commit `83cd776d5`.

## Problem

The project has two texts about the size of a crate, and they disagree.

- The skill `rust-style` says: split a crate only when a dependency forces the split, and do not
  split by topic alone.
- RFD 5, determination 12, says: 15 entries is a soft guide, a natural boundary of meaning also
  forces a split, and a crate without a boundary keeps its finding.

Neither text gives a limit that a tool can check. The second text accepts a finding forever. RFD
12 used the second text to allow one cut "for this RFD only". So each new split starts with a
discussion about the rule, not about the crate.

The result is a baseline of accepted findings. The file `.deslop-please.allow` holds 78 lines of
the lint `wide-directory`. A reader of such a crate searches the listing of `src/`. A user of such
a crate pays for each dependency of each part.

The splits make a second problem. A sub-group directory, for example `crates/engine/core`,
receives the new crates. Some sub-group directories then hold more than 15 crates, and the same
lint reports them.

This RFD uses two terms. A group is one of the nine sets of crates, A to I, that get one RFD each.
A sub-group directory is a directory between the layer and the crate, such as
`crates/data/world`.

## What is known

Each number comes from the command in the table, run at commit `83cd776d5`.

| Fact | Value | Command |
|---|---|---|
| lines of `wide-directory` in the baseline | 78 | `grep -c '^wide-directory' .deslop-please.allow` |
| of these, a subdirectory of a `src/` | 2 | `grep '^wide-directory' .deslop-please.allow \| grep -vc '/src/$'` |
| version of the lint | 0.2.0 | `grep DESLOP_PLEASE_VERSION xtask/src/debt.rs` |
| members of `crates/wire` | 13: 12 crates and `bedrock/` | `ls crates/wire \| wc -l` |
| crates in `crates/data/world` | 9 | `ls crates/data/world \| wc -l` |
| crates in `crates/data/worldgen` | 11 | `ls crates/data/worldgen \| wc -l` |
| crates in `crates/engine/core` | 12 | `ls crates/engine/core \| wc -l` |
| crates in `crates/rules/inventory` | 9 | `ls crates/rules/inventory \| wc -l` |
| workspace dependencies with a path | 197 | `grep -c 'path = "crates/' Cargo.toml` |
| Rust files with a path `../../../` | 8 | `grep -rl --include='*.rs' '\.\./\.\./\.\./' crates tools examples xtask` |

**The check of the lint.** The author read the source of `deslop-please` 0.2.0, file
`src/lint/layout.rs`. The lint `wide-directory` counts the members of each directory. A member is
a source file, or a directory that holds a source file at any depth. Test code counts. A directory
with more than 15 members is a finding. So `lib.rs` is one of the 15 entries of `src/`. The lint
applies to each directory of the workspace, not only to `src/`. A sub-group directory with 16
crates is a finding of the same lint. The lint does not check the meaning of a crate.

**The crate map.** The maintainer approved a map of cuts for 38 crates in nine groups, A to I.
A script made the map from the `use` edges at commit `db6b4dbad`. The map marks 13 of its 64 new
crates as "count-only": such a part passes the count, and has no dependency and no user of its
own. Without those parts, 11 of the 38 crates stay above 15 entries. The map found no cut for 2
more crates, one in group A and one in group D. The map has no cut for 35 other crates outside
the groups. The map is not a tracked file. Each group RFD prints its part of the map.

**Work that changes the counts.** The map is older than RFD 12 and RFD 13. RFD 12 adds 2 crates
to `crates/wire`. RFD 13 adds 4 crates to `crates/data/worldgen` and 1 crate to
`crates/rules/worldgen`. The author added these crates to the counts of section "Proposal". This
is arithmetic on the crate lists of the two RFDs, not a measurement.

**Tools that read a crate path.** The author read these files.

- `xtask/src/layer_dependencies.rs` and `xtask/src/crate_map.rs` take the layer from the second
  component of the path. A sub-group directory does not change the layer.
- `xtask/src/crate_map.rs` takes the heading of a crate from the prefix of its name.
  `docs/crates.md` holds no path, so a move does not change it.
- `tools/mcrs_minecraft_update/src/crate_dirs.rs` reads the directory of a crate from the
  workspace. It holds no path of a sub-group directory.
- `AGENTS.md` names `crates/<layer>/` only. `CLAUDE.md` is a link to it.

## Determination

The maintainer decided these points.

1. **The `src/` directory of a crate holds at most 15 entries, and `lib.rs` is one of them.**
2. **Each part of a split has a meaning: a dependency of its own or a user of its own.** A part
   that only lowers the count is not a crate.
3. **No exception exists.** No crate keeps a line of `wide-directory`, and no RFD offers an
   exception. A crate with no cut that satisfies points 1 and 2 has a defective design. That
   crate gets a new design, not an allowance.
4. **The crate map of the groups A to I is approved** as the start of the group RFDs, with its
   table of sub-group directories.
5. **The sub-group directories of section "Proposal" are accepted.** This includes
   `crates/data/density` for the five density crates of RFD 13. It settles open question 4.
6. **The loot crate and the command graph crate get a new design, not an exception.** This settles
   open questions 1 and 2.
   - Loot: the key generator writes the empty registry identities into `registry_keys.rs`. Stage A
     of this work adds 15 entries. A later stage removes the eight type enums that no code reads.
   - Command graph: the reported module cycle was false, because the check matched variant names
     as types. The crate splits into `mcrs_command_graph`, `mcrs_command_syntax` and
     `mcrs_command`.
   - Each of the two designs gets its own RFD.
7. **RFD 12, determinations 3 and 7, fail the meaning rule.** No exception applies. The split of
   the text crate gets a new design. This settles open question 3.

8. **The meaning test is strict. It reads the full normal dependency tree of a crate, not its
   manifest.**
   - A part has a user of its own only when one crate builds without the remainder. The normal
     dependency tree of that crate holds the part and does not hold the remainder.
   - A part has a dependency of its own only when the build of the remainder does not pull that
     dependency. The normal dependency tree of the remainder does not hold it.
   - A dev-dependency does not count.
   - The reason is the layer rule of `AGENTS.md`: "A user takes any prefix and pays for nothing
     above it." A user that gets the remainder through another crate pays for the remainder.

   This point replaces the manifest wording of the two tests. It settles open question 5.
9. **A type that exactly one other file of its crate names lives in that file.** The rule applies
   to each crate of the workspace, not only to a crate with a finding. A type that two or more
   files of its crate name keeps its own file.
10. **Generated key files live in `<domain>_key` crates.** `mcrs_minecraft_registry_catalog` is
    the reader of each key crate.
11. **The generator writes no file and no item without a reader.**
12. **The type `Registries` gets a builder that keeps its invariants.** That builder gets its own
    RFD. `mcrs_minecraft_registries` gets no cut before that RFD. This is an order of work, not
    an exception: the crate still ends with no line of `wide-directory`.
13. **A cut has a meaning when a production crate takes the lower part without the upper part.**
    The lower part is the part that the other part depends on. Thus an upper part with no
    dependency of its own can pass.

The third determination of 2026-12-06 settles open questions 7 to 11.

14. **Two parts with no edge between them: a witness on one side is enough.** A witness is a
    production crate that builds with one part and without the other. The split lets that user
    build without the other part. This settles open question 7.
15. **A cut into three parts or more: each pair of parts needs a witness.** One side of the pair
    is enough, as in determination 14. Thus a part is not tested only against the remainder.
    This settles open question 8.
16. **An own dependency of the upper part does not count when no crate takes the lower part
    alone.** No build of a user changes, so the cut spares nothing. The dependency test needs
    one production crate that builds with the lower part and without the upper part. This
    settles open question 10.
17. **The placement rule of determination 9 runs one pass, and it counts only types that a file
    uses as a parameter or as a result.** A type that a file only holds in a field or in a body
    does not count as a name. The rule does not run again on the new files. This settles open
    question 11.
18. **A leaf crate has no user.** A binary and a top plugin are leaf crates. A binary that is
    over the count splits into separate programs. Each program is a crate with its own
    dependency set. For the update tool, the key generator is a second program. This settles
    open question 9 for binaries.
19. **A test scene or a fixture in `src/` leaves `src/`.** It moves to the `tests/` directory of
    its crate when one crate uses it. Otherwise it moves to the canonical fixtures crate that
    `docs/crates.md` names.

The fourth determination of 2026-12-06 comes from RFD 21. The coordinator decided it for the
maintainer, who delegated the design decisions.

20. **Reading A: the placement rule makes no lint finding.** A move into the file that names a
    type can make a `module-cycle`. Then the type moves into the one file that holds it in a
    field. The type still leaves its own file. A file size gives no bound on the move.
21. **Reading B: a type that has derives only lives in its one holder.** The type has no `impl`
    block and no impl that a person wrote, and no file names it. A holder is a file that has the
    type in a field or binds it as an associated type. The reading also applies to existing
    code. A file that breaks it moves when a change next touches it.
22. **Reading C: a file holds a primary item.** An impl goes into the file of its type. A
    function that exactly one file of its crate calls goes into that file.
23. **Reading D: the target of a `Deref` is a result.** A file that implements `Deref` for a type
    names the `Target`, so the target type lives in that file under determination 9.
24. **A small crate is allowed when it is a shared dependency that holds one real abstraction.**
    A cursor, a grammar and a key set are examples. A crate with only `lib.rs`, or with little
    code, passes when two or more crates share it. A crate for one helper function is not
    allowed. The helper stays with its owner.

A determination of 2026-12-06 comes from RFD 22. The coordinator decided it for the maintainer,
who delegated the design decisions.

25. **A crate of `tools/` is not a witness.** The crates of `tools/` are outside the layers. A
    tool does not give a meaning to a cut of a library. This settles open question 9 for
    `tools/`. The question stays open for `examples/`.

A determination of 2026-12-11 comes from RFD 48. The coordinator decided it for the maintainer,
who delegated the design decisions.

26. **A set that a user takes whole needs no witness for a cut inside it.** A set whose members
    one static registry selects, and that RFD 2 calls taken whole, needs no witness for a cut
    inside it. The edges between the parts go one way. No part is a crate for one helper
    (determination 24). Each part has at most 15 entries. The lower part holds the items that
    members of two or more parts name. Determinations 1 and 3 do not change: the count of 15
    stays, and no crate keeps a line of `wide-directory`. A command checks the registry and
    the users of the set, as section "The dispatch of the placers" of RFD 48 shows.

A determination of 2026-12-11 comes from RFD 46. The coordinator decided it for the maintainer,
who delegated the design decisions.

27. **`mcrs_minecraft_item_shape` splits into the shape with its value view, and the codecs.**
    The lower part keeps the shape data, the value view, the text tape and the wire check. The
    upper part `mcrs_minecraft_item_shape_codec` holds the saved read, the saved write, the wire
    read and the wire write. The cut passes determination 13: `mcrs_minecraft_item_equipment`
    builds with the lower part and without the upper part. The edge goes one way. Each part has
    at most 15 entries, and no file of either part is over the `long-file` limit.

The maintainer also gave a correction to the check command. The command is
`cargo tree -i <crate> -e normal --prefix none`. A plain `cargo tree -p` prints the whole
workspace, because `feature-unification = "workspace"` is set.

The author proposes the rest of this RFD: the commands of the two tests, the texts of section
"Proposal", the migration and the order. The author also counted the directories again with the
crates of RFD 12 and RFD 13, which the approved table does not have. Open question 6
stays open. Open question 9 stays open for `examples/`.

## Proposal

### The rule

This is the normative statement of the rule. Each other text gives the limit and refers to this
statement.

> **The crate rule.**
>
> 1. **Count.** Each directory of the workspace holds at most 15 members. A member is a source
>    file, or a directory that holds a source file. Thus the `src/` of a crate holds at most 15
>    entries with `lib.rs`. A directory under `crates/` holds at most 15 crates or sub-group
>    directories.
> 2. **Meaning.** A crate is one abstraction. When a crate splits, each part satisfies one of
>    these tests, and the pull request names which one:
>    - **Own dependency.** The part needs a dependency that the remainder does not need. After
>      the cut, the normal dependency tree of the remainder does not hold that dependency.
>    - **Own user.** One production crate, at minimum, builds with the part and without the
>      remainder. Its normal dependency tree holds the part and does not hold the remainder.
>      When the part depends on the remainder, the test is the opposite: one production crate
>      builds with the remainder and without the part.
> 3. **No exception.** The baseline gets no new line of `wide-directory`, and no line stays.
>    When no cut satisfies items 1 and 2, the crate gets a new design in an RFD.

Proposed details of the meaning tests:

- A dependency is an external crate or a workspace crate. A sibling part of the same cut is not
  a dependency of its own. The remainder is not a dependency of its own.
- The normal dependency tree of a crate is each crate that its build compiles: its normal
  dependencies, their normal dependencies, and so on. A crate that reaches the remainder only
  through a dev-dependency does not hold the remainder.
- A user that names only the part in its manifest fails the test when one of its dependencies
  uses the remainder. The name in the manifest decides nothing.
- A production crate is a crate under `crates/` that is not a fixture crate. A leaf crate has
  no user (determination 18). A crate of `tools/` is not a witness (determination 25). Open
  question 9 stays open for the crates of `examples/`.
- Proposed: an upper part that passes by the opposite test also has one production user, at
  minimum. A part that no production crate uses spares no build.
- **The command.** `cargo tree -i <crate> -e normal --prefix none | cut -d' ' -f1 | sort -u`
  lists each crate whose build holds `<crate>`. This RFD calls that list the crates above
  `<crate>`. Do not omit `-e normal`: without it the list holds the dev-dependencies. Do not use a
  plain `cargo tree -p <user>`: `.cargo/config.toml` sets `feature-unification = "workspace"`,
  and that command prints the tree of the full workspace.
- **The check after the cut.** The user is in the list of the part and is not in the list of the
  remainder. For the dependency test, the remainder is not in the list of the dependency.
- **The check before the cut.** The part is not a crate yet, so the cut table of the RFD uses
  the items. With `grep`, find each crate that names a public item of the files of the
  remainder outside test code. Each of these crates pays for the remainder, and each crate
  above one of them pays for it too. The user passes when it is not one of these crates and is
  in the list of none of them.
- For the dependency test before the cut, `grep` the files of the remainder for the dependency.
  Then make the list of the dependency. No other dependency of the remainder is in that list.
- A file that moves to the existing crate that owns its concept needs no test. The rule applies
  to that crate after the move.
- A part can depend on the remainder or the remainder can depend on the part, never both.

**Who does each check.**

| Item of the rule | Check | Who runs it |
|---|---|---|
| Count | `deslop-please` 0.2.0, lint `wide-directory`, against `.deslop-please.allow` | The debt check of `xtask`, on each commit and in CI |
| Meaning | The deps column and the users column of the cut table, with the check before the cut. Then the output of the check after the cut, in the pull request | The author of the group RFD, then the review pass of RFD 1, then the reviewer of the pull request |
| No exception | `grep -c '^wide-directory' .deslop-please.allow` goes down and ends at 0 | The reviewer of each split pull request |

The lint cannot check the meaning. A cut table without the name of the own dependency or the own
user of each part does not pass the review.

### The texts that change

One pull request applies these changes when the maintainer publishes this RFD (step 1 of section
"Migration").

**`.agents/skills/rust-style/SKILL.md`, section "Crates and modules", first item.** The new text:

> - **Prefer small crates.** A crate is one abstraction. The `src/` of a crate holds at most 15
>   entries with `lib.rs`. Split a crate only into parts that each have a dependency of their own
>   or a user of their own. Do not split to lower the count alone. No crate keeps a
>   `wide-directory` finding. RFD 14 gives the rule and its tests.

The sentence "Do not split by topic alone" ends. The words "a handful of files" end, because the
count is now exact.

**RFD 5, determination 12.** RFD 5 is in the state prediscussion, so the text changes in place.
The new text:

> 12. **The crate rule of RFD 14 applies.** Each crate of this RFD has at most 15 entries in
>     `src/`, and each part has a dependency of its own or a user of its own. No finding of
>     `wide-directory` is accepted. No crate is provisional, and no review after a step decides
>     the map.

The sentences about a soft guide, a natural boundary and an accepted finding end.

**`AGENTS.md`, section "Rust style and comments", item "Prefer small crates".** Proposed: add one
sentence, "The crate rule of RFD 14 gives the limit of 15 entries and the tests of a split." The
layer list of `AGENTS.md` does not change, because it names no path below a layer.

**`.agents/skills/rust-style/SKILL.md`, the review checklist.** Proposed: one line that asks for
the own dependency or the own user of each new crate.

Determinations 8 to 11 change these texts in one more pull request.

**`.agents/skills/rust-style/SKILL.md`, item "Prefer small crates".** Proposed: the sentence
about the two tests gets the words "by the full normal dependency tree, not by the manifest".

**`.agents/skills/rust-style/SKILL.md`, item "Name the file after its primary item".** Proposed:
add the text of determination 9. "A type that exactly one other file of its crate names is not a
primary item. It lives in that file."

**`tools/mcrs_minecraft_update/README.md`.** Proposed: add determinations 10 and 11. The
generator writes a key file into the `<domain>_key` crate of its owner row. It writes no file and
no item for a registry that no crate reads.

### The sub-group directories

Item 1 of the rule applies to a sub-group directory. The table gives each directory that passes
15 crates after the approved cuts, and the new directory that takes the excess. The names of the
new directories come from the approved map.

| Directory | Today | After the cuts | New sub-group directory | Existing crates that move |
|---|---|---|---|---|
| `crates/data/world` | 9 | 16 (groups A, C) | `crates/data/storage` | `chunk`, `volume`, `heightmap`, `anvil`, `save` |
| `crates/data/worldgen` | 11 | 20 (RFD 13, groups A, I) | `crates/data/feature` | `worldgen_feature` |
| `crates/engine/core` | 12 | 17 (group E) | `crates/engine/host` | `engine_host`, `engine_server`, `engine_edge` |
| `crates/wire` | 13 | 17 (RFD 12, group B) | five directories, see below | all 12 crates |

Names in the table drop the prefix `mcrs_minecraft_`.

`crates/wire` holds crates and one sub-group directory today. After the move it holds only
sub-group directories, as the layers `base`, `data`, `rules`, `engine`, `vanilla` and `render` do.

| Sub-group directory | Crates today | Crates after RFD 12 and group B |
|---|---|---|
| `crates/wire/nbt` | `nbt`, `nbt_path`, `snbt` | 3 |
| `crates/wire/text` | `text`, `text_flatten`, `lang` | 5 |
| `crates/wire/codec` | `wire`, `wire_macros` | 2 |
| `crates/wire/protocol` | `protocol`, `profile` | 2 |
| `crates/wire/core` | `core`, `fixtures` | 4 |
| `crates/wire/bedrock` (exists) | 4 crates | 6 |

The counts after all the approved cuts:

| Directory | Crates |
|---|---|
| `crates/data/storage` | 9 |
| `crates/data/world` | 7 |
| `crates/data/feature` | 5 |
| `crates/data/worldgen` | 10 |
| `crates/data/density` | 5 |
| `crates/engine/host` | 6 |
| `crates/engine/core` | 11 |
| `crates/data/registry` | 13 |
| `crates/data/entity`, `crates/data/item`, `crates/rules/inventory` | 11 each |
| `crates/rules/ui`, `crates/vanilla/player` | 10 each |

`crates/rules/inventory` needs no new directory. `crates/network` and `crates/app` hold crates
without a sub-group directory and stay below 15.

These counts include the parts that the map marks as count-only. Item 2 of the rule fails those
parts, so a group RFD can lower a count. The script of the map read the direct users only. Thus
the strict test of determination 8 can fail a part that the map does not mark. Each group RFD
tests each part of its group again. A group RFD that adds a crate to a directory gives the
new count of that directory.

`crates/data/worldgen` ends at exactly 15 without the density crates. Determination 5 moves the 5
density crates of RFD 13 to `crates/data/density`, which leaves 10. This changes the paths that
RFD 13 states, and RFD 13 follows this RFD.

A move changes no layer. `data/storage` and `data/feature` stay in layer 4, `engine/host` stays
in layer 5, and each new directory of `wire` stays in layer 2.

## Migration

Each step is one pull request. Steps 2 to 4 are `refactor` pull requests: they move directories
and change no behaviour.

1. **The rule texts.** Apply the changes of section "The texts that change". This step merges
   with the publication of this RFD.
2. **The directories of `wire`.** Wait until the work of RFD 12 merges, because that work adds
   crates to `crates/wire`. Then move the 12 crates of `crates/wire` and the 2 crates of RFD 12
   into the five new directories.
3. **The directories of `data`.** Move the 5 crates to `crates/data/storage` and move
   `worldgen_feature` to `crates/data/feature`. This step waits for nothing.
   `crates/data/worldgen` then holds 10 crates, and 14 after RFD 13.
4. **The directory of `engine`.** Move the 3 crates to `crates/engine/host` before the first
   pull request of group E.

The pull request of each move does these edits.

- Move each crate with `git mv`, so that the history follows the files.
- In the root `Cargo.toml`, add the new directory to `members` and change each `path` of a moved
  crate. In step 2, `crates/wire/mcrs_*` ends and the five `crates/wire/<directory>/*` lines replace
  it.
- In `.gitattributes`, change each line that names a moved crate.
- In `.agents/rules/codec.md` and `.agents/rules/memory.md`, change each `paths` line that names
  a moved crate. 13 lines name one today.
- In `.deslop-please.allow`, change the prefix of each line of a moved crate. Add no line.
- In `xtask/src/` and `tools/mcrs_minecraft_update/src/`, change each path literal that names a
  moved crate. `xtask/src/parity` names the directory of `mcrs_minecraft_fixtures` 3 times.
- No file of `.github/` names a moved crate today. Check again in the pull request.
- In `docs/`, `docs-site/src/` and `.agents/`, change each path of a moved crate. Do not edit a
  published RFD: its paths are a record of its commit.
- In step 2, a crate of `wire` goes one level down. Correct each relative path that leaves the
  crate. Two of the 8 files with `../../../` are in `wire`: `mcrs_minecraft_core/src/version.rs`
  and `mcrs_minecraft_protocol/tests/it/main.rs`.
- Run `cargo run -p xtask -- crate-map`. The file `docs/crates.md` must not change.

`AGENTS.md` needs no edit in steps 2 to 4. Its layer list names `crates/<layer>/` only.

The check of a move is the same for each step:

- `git grep -n '<old path of the crate>/' -- ':!docs/rfd'` prints nothing, for each moved crate;
- `cargo run -p xtask -- commit` passes;
- `cargo nextest run --workspace` passes;
- `grep -c '^wide-directory' .deslop-please.allow` gives the same number as before the move.

`AGENTS.md` allows three open migrations at a time. Each of steps 2, 3 and 4 is one migration.
The work of RFD 12, the work of RFD 13 and the new design of the loot crate are also open
migrations. Start a step only when fewer than three migrations are open. A group RFD starts its
code when its directory move is merged.

## The order of the group RFDs

Each group gets one RFD, with its cut table, its deps and users, and its migration. The letters
give the order. A group can start earlier when each item of its column "Waits for" is done.

| Group | Subject | Waits for |
|---|---|---|
| A | Keys move to the crates that own them | Step 3 (`data/storage`, `data/feature`). The loot crate waits for its new design (determination 6). |
| B | Vocabulary of the wire layer | Step 2. RFD 12 merged. |
| C | World data | Step 3. Group A, because one new crate takes files from a crate of A and from a crate of C. Group B, because one file of B moves into a crate that C cuts. |
| D | Small rules crates | Group A, because one cut removes a dependency on a crate of A. The command graph crate waits for its new design (determination 6). |
| E | Engine crates | Step 4. This RFD amends RFD 7. |
| F | Vanilla crates and tools | Group E, because the new vanilla crates depend on the new engine crates. |
| G | Attributes and registries | Nothing. One cut needs a code change first, and its RFD says which. |
| H | Render data | RFD 12 merged. The open refactor of the render crates merged. |
| I | Worldgen features | RFD 13 merged. Step 3 (`data/feature`). |

Rules for each group RFD:

- It states the own dependency or the own user of each part, with the check before the cut of
  section "The rule" and its output.
- It applies determinations 9 to 11 to each crate of the group before it cuts the crate, and
  counts the entries again.
- It keeps no part that the map marks as count-only, unless it shows that the part passes item 2
  of the rule. For a crate that then has no valid cut, it gives a new design.
- It changes each open RFD that names the same crates. RFD 7 is in the state prediscussion, so
  group E changes it in place. RFD 7 names crates that the map does not have, for example
  `mcrs_engine_tile`. Group E gives one map.
- It removes the `wide-directory` line of each crate that it cuts, in the pull request that
  finishes the cut.

The crates outside the groups A to I have no cut in the map. Their count is 35. Each of them
needs an RFD with a new design. This RFD does not order those RFDs.

## Options not chosen

- **Keep 15 as a soft guide (RFD 5, determination 12).** A crate without a boundary keeps its
  finding. The maintainer refused: a wish for an exception is a symptom of a defective design.
- **Split only for a dependency (the `rust-style` text).** A cut where a user takes one part
  alone is not allowed then. The own-user test allows it, and a tool can show it.
- **Read the manifest for the two tests.** The first text of this RFD proposed this. A user that
  names only the part can get the remainder through another crate, and then the cut spares that
  user nothing. The maintainer refused (determination 8).
- **Split to the count without a test of meaning.** Each crate passes the lint. A part that has
  no dependency and no user of its own is a module with a manifest. The maintainer refused.
- **Raise the limit of the lint.** `deslop-please` holds 15 as a constant. A fork of the lint is
  an exception in another form.
- **One flat directory per layer.** `crates/data` would hold more than 60 crates.
- **Leave the sub-group directories to each group RFD.** Two groups fill `crates/data/world`, and a
  move in the middle of a cut conflicts with the cut. One move before the groups is cheaper.

## Open questions

1. Settled by determination 6: the loot crate gets a new design.
2. Settled by determination 6: the command graph crate gets a new design.
3. Settled by determination 7: the text split of RFD 12 gets a new design, with no exception.
4. Settled by determination 5: `crates/data/density` holds the density crates.
5. Settled by determinations 8 and 13: the tests read the full normal dependency tree. A part
   that depends on its remainder passes when a production crate takes the remainder without it.
6. **The order of the 35 crates outside the groups.** No RFD orders them yet.
7. Settled by determination 14: a witness on one side is enough.
8. Settled by determination 15: each pair of parts needs a witness.
9. Settled for binaries by determination 18: a leaf crate has no user. Settled for `tools/` by
   determination 25: a crate of `tools/` is not a witness. The limit for the crates of
   `examples/` as users stays open.
10. Settled by determination 16: the own dependency of an upper part needs a user that builds
    with the lower part alone.
11. Settled by determination 17: the placement rule runs one pass and counts only parameters
    and results.

## What would reopen this

- A group RFD shows a crate that is one abstraction, has more than 15 entries, and has no design
  with a valid cut. The rule says that this case does not exist.
- The two tests pass a part that a reader calls a split by count, or fail a part that has a clear
  user. Then the tests change, not the count.
- A new version of the lint changes what a member is.

## Objections

The review pass of RFD 1 has not run. A second agent that did not write this RFD reads it before
the maintainer makes the determination. Its objections go here.

## References

- RFD 1: Requests for Discussion. `docs/rfd/0001-requests-for-discussion.md`.
- RFD 5: Split the client GUI into crates by screen, determination 12.
  `docs/rfd/0005-gui-crates.md`.
- RFD 7: Crate map of the engine layer. `docs/rfd/0007-engine-crate-map.md`.
- RFD 12: Split the text crate with open recursion. `docs/rfd/0012-text-crate-split.md`.
- RFD 13: Split the density crate along its hot and cold paths. Not merged into this branch.
- `.agents/skills/rust-style/SKILL.md`, section "Crates and modules".
- `deslop-please` 0.2.0, `src/lint/layout.rs`: the definition of `wide-directory`.

## Status

2026-12-06: the maintainer made the determination. Determinations 5 to 7 record the answers to
open questions 1 to 4. Open questions 5 and 6 stay open. The state is published. The RFD of the
loot crate, the RFD of the command graph crate and the new design of the text split each need an
own RFD. The texts of section "The texts that change" apply in step 1 of section "Migration".

2026-12-06, second determination: the maintainer made determinations 8 to 13. Determination 8
makes the meaning test strict and replaces the manifest wording of the two tests in section "The
rule". Determinations 9 to 11 give the placement rules for a type with one reader and for the
generated key files. Determination 12 orders the work on `mcrs_minecraft_registries`.
Determination 13 gives the test of an upper part. Open question 5 is settled. Open questions 7
to 11 are new, and open questions 6 to 11 stay open.

2026-12-06, third determination: the maintainer made determinations 14 to 19 and the correction
of the check command. They settle open questions 7, 8, 10 and 11, and open question 9 for
binaries. Determination 19 moves each test scene and fixture out of `src/`. Open questions 6 and
9 stay open.

2026-12-06, fourth determination: RFD 21 adds determinations 20 to 24. They give the four readings
of the placement rule and the rule on small crates.

2026-12-06, determination from RFD 22: the coordinator made determination 25 for the maintainer.
A crate of `tools/` is not a witness. Open question 9 is settled for `tools/` and stays open for
`examples/`. Open question 6 stays open.

2026-12-11, determination from RFD 48: the coordinator made determination 26 for the maintainer.
A cut inside a set that one static registry selects follows the one-way `crate::` edges and
needs no witness. The count of 15 stays.

2026-12-11, determination from RFD 46: the coordinator made determination 27 for the maintainer.
`mcrs_minecraft_item_shape` splits into the shape and its codecs.
