# RFD 51: Crate boundaries by capability

- Authors: andreypfau
- State: discussion
- Labels: crate, process
- Supersedes: RFD 14 (`docs/rfd/0014-crate-rule-and-layer-groups.md`), RFD 26
  (`docs/rfd/0026-crate-cut-criteria.md`)

This RFD says when code is a crate of its own, when two crates are one, and how code is placed
inside a crate. It replaces the crate rule of RFD 14 and the cut criteria of RFD 26. RFD 1 has no
partial supersession, so this RFD restates each determination of the two RFDs that stays, and
gives the reason for each one that goes. Read this RFD before you add, split or merge a crate.

The principle comes from RFD 2: "Independent capabilities, cohesive implementation". Section
"Determination" lists what the maintainer decided on 2026-12-12. The text marks each other point
as proposed.

## Problem

RFD 14 made a count the gate of a crate: at most 15 entries in `src/`, with no exception. It
also asked for a meaning test for each cut. When no cut passed the meaning test, both rules
could not hold. Later determinations added exceptions under other names: an order of work, a
leaf without a user, a small shared crate, a set that a user takes whole.

Agents moved code to meet the count. A crate became a unit of the count, not a unit of reuse.
Files that one reader must follow together went into different crates. A rule that gave the
count the force of a principle, and an undefined term "primary item", made each split a duty.

The cost of a crate is real. Each crate adds a manifest, a public surface, a path that a reader
follows, and a rename when code moves. A count that crates satisfy does not measure that cost
or the benefit.

## What is known

Each number comes from the command beside it, run at commit `3ce2a65d18`.

| Fact | Value | Command |
|---|---|---|
| crate manifests under `crates/` | 372 | `find crates -name Cargo.toml -not -path '*/target/*' \| wc -l` |
| crates with exactly 15 entries in `src/` | 54 | the loop below |
| crates with 12, 13 and 14 entries | 22, 26, 31 | the loop below |
| crates with more than 15 entries | 4: 16, 16, 23 and 29 | the loop below |
| lines in `.deslop-please.allow` | the file does not exist | `ls .deslop-please.allow` |

The loop is
`for d in $(find crates -name Cargo.toml -not -path '*/target/*' -exec dirname {} \;); do [ -d $d/src ] && ls $d/src | wc -l; done | sort -n | uniq -c`.

54 crates have exactly 15 entries, and the lint sees no crate above 15. Thus the count is a
target, not a natural property of the code. The four crates above 15 pass the gate because the
lint counts differently from `ls`. `mcrs_minecraft_worldgen_feature` (29) is under
`crates/data/feature/`, which no glob of `members` in the root `Cargo.toml` names. Four modules
of `mcrs_minecraft_network` (23) are behind a feature. `mcrs_minecraft_render_frame` and
`mcrs_minecraft_gui_render` (16 each) hold a shader entry that is not Rust.

`xtask/src/debt.rs` runs `deslop-please` 0.2.0 and fails when it reports any finding. The lint
`wide-directory` reports a directory with more than 15 members. Thus the count is a gate in the
commit check and in CI today.

`crates/profiles.json` holds the rows of the profile check of RFD 26. The profiles are proxy,
bot, kernel caller, minigame server, online world map, model and structure viewer, and
anti-cheat.

## Determination

The maintainer decided these points on 2026-12-12.

1. **This RFD supersedes RFD 14 and RFD 26.** It restates each of their determinations that
   stays.
2. **The limit of 15 entries in `src/` is no longer a gate.** It is a signal for review.
3. **A crate exists for a reason that a person can check.** Section "When code is a crate"
   gives the reasons that are allowed and the reasons that are not sufficient.
4. **A future consumer justifies a crate only when it is concrete.** The pull request or the RFD
   names it.
5. **A merge of crates is not a merge of files.** Modules keep the responsibilities apart
   inside the merged crate.
6. **A determination is made by a person, as RFD 1 says.** An agent can make a choice inside a
   published determination. It does not make a new determination for the maintainer.

## When code is a crate

### The reasons that are allowed

A crate is a unit of reuse, of dependency management and of compilation. A new crate, or a cut
of a crate that exists, names one of these reasons. The pull request gives the evidence.

| Reason | Evidence |
|---|---|
| A user takes a meaningful capability without the rest | A production crate or a profile row builds with the part and without the rest. Section "The checks" gives the commands. |
| The boundary isolates a heavy or optional dependency | The stand-alone tree of the user does not hold the dependency. |
| The code builds for a target platform that the rest does not | The crate builds for that target, for example `wasm32` or `no_std`. |
| A user replaces or removes the implementation | A plugin or a crate that a user can leave out, with the user named. |
| The code has a distinct feature configuration | A feature gates a dependency, and the build with the feature off does not hold the crate. |
| The boundary isolates `unsafe` code or a foreign interface | The `unsafe` or FFI code is in the crate, and the rest has none. |
| The cut gives a measured benefit in compile time | A clean and an incremental build, before and after, with the command. |
| The boundary keeps a useful direction of dependencies | The part needs nothing of the layer of the rest, as the layer test says. |
| Several subsystems share an independent contract | Two or more crates use the contract, and the contract has its own meaning and invariants. |
| Another concrete reason | The reason with a check that a reviewer can run. |

### The reasons that are not sufficient

Each of these, alone, does not justify a crate.

- A new type.
- "One responsibility". A module separates responsibilities.
- A large module. A large module gets submodules.
- Use by several crates. Shared use justifies a crate only as a contract, as the table says.
- A lint diagnostic that the cut removes.
- A reuse that nobody can name.
- Symmetry with other crates.
- A smaller context for an agent.

### A future consumer

A consumer that does not exist yet justifies a crate only when it is concrete. Concrete means one
of these: a crate that an issue plans, a row of `crates/profiles.json`, or a named project outside
the repository. The pull request or the RFD names the
consumer. "A proxy could use it" is not concrete.

### The factors

Proposed. A person who decides on a boundary weighs these factors. No factor decides alone, and
no numeric score combines them.

- The cost for each user: dependencies, compile time and concepts to learn.
- Cohesion: whether the parts are understood, used and changed together.
- Encapsulation: whether the cut makes an internal item public.
- The public surface: the items and paths that a user must know.
- Maintenance: manifests, renames, documentation and the review of moves.
- Navigation: the path that a reader follows to understand one behaviour.

### The signals for a merge

Proposed. These signals suggest that two crates are one. No signal alone decides.

- Users always take the two crates together, and changes touch both.
- The split makes internal items of one crate public for the other.
- One crate exists only to serve the other.
- A type and the operations that keep its invariants are in different crates.
- The split isolates no dependency.
- The split gives no measured gain in compile time.
- The split makes the API more complex for a user.
- The split adds an abstraction, such as a trait or a callback, that has no value beside the
  split.

A merge of crates is not a merge of files. The merged crate keeps one module for each
responsibility.

### A set that a user takes whole

Proposed. RFD 2 calls some parts of mcrs taken whole, such as the vanilla world generator. Such a
set is one capability. It is one crate of any size, unless a reason of this RFD holds for a part
of it. This answers question 1 of RFD 48: the count yields, and the witness test does not apply
inside such a set. A cut that RFD 48 already made stays until an issue evaluates it again.

## Inside a crate

Proposed. These rules replace the placement rules of RFD 14 and step 1 of RFD 26. They are
defaults of cohesion, not counts. A reviewer applies them with judgment.

- **A module separates a responsibility.** A crate that holds several responsibilities gives each
  one a module. A module with submodules is a directory.
- **A file holds code that a reader follows together.** A file has the name of the concept that
  it holds. When one type is that concept, the file has the name of the type.
- **The term "primary item" is dropped.** It had no definition, and readings counted functions,
  types and impls in different ways. Thus the rule "three primary items is three files" ends.
  Three types of one concept can share one file. Three unrelated concepts are three modules.
- **An impl stays with its type.** An inherent impl and a trait impl for a type of the crate go
  into the file of that type. A trait impl for a type without a file in the crate, such as
  `Option` or `Vec`, stays with the trait. This keeps determination 4 of RFD 20.
- **A function that is a step of one caller lives with that caller.** A function that is an
  operation of a type, such as a constructor, lives with the type, also when only one file calls
  it.
- **A type that is a detail of one user lives with that user.** A type that has its own
  invariants or its own operations keeps its own file, also when only one file names it.
- **A move fixes the residue that it touches.** When code moves and an abstraction loses its
  reason, the same change removes the abstraction.

## The signal of 15 entries

Proposed. The number of entries in a `src/` directory is a signal for review. A reviewer who sees
more than 15 entries asks whether the crate holds more than one capability, and whether its
modules separate its responsibilities. The answer can be "no change". A count never justifies a
cut, a merge of files or a new module.

The same holds for the number of crates in a directory under `crates/`. The sub-group
directories that exist today stay. A new sub-group directory needs a reason of navigation, not a
count.

### The transition of the gate

This RFD does not change CI. A follow-up change makes the debt check of `xtask` report the
findings of `wide-directory` and not fail on them. The other lints of `deslop-please` stay gates
until a decision of their own.

Until that change merges, `wide-directory` stays a gate. A contributor whose change takes a
directory over 15 members does these steps.

1. Check whether a reason of this RFD gives a cut. If one does, make the cut.
2. Check whether the rules of "Inside a crate" give a better layout. If so, use it.
3. If neither step gives a correct design, do not add a crate, a file, a module, a feature or an
   `#[expect]` only to pass the gate. Follow the procedure of RFD 2, "Architecture before
   metrics", and give the conflict to the maintainer with the evidence.

## The tests of reuse

These definitions and tests stay from RFD 14 and RFD 26. They are the evidence for the reasons
"a user takes a capability without the rest" and "a useful direction of dependencies".

### Definitions

- **A production crate** is a crate under `crates/` that is not a fixture crate.
- **A leaf crate** has no user. A binary and a top plugin are leaf crates.
- **A witness** of a cut is a production crate that builds with one part and without the other.
  Its normal dependency tree holds the one part and does not hold the other. A dev-dependency
  does not count. A crate of `tools/` is not a witness. A crate of `examples/` is not a witness,
  but it can be the root crate of a profile row.
- **A profile** is a kind of user with the costs that it refuses. A profile row of
  `crates/profiles.json` makes it a witness, as a production crate is.

### The profiles

| Profile | It builds | It refuses |
|---|---|---|
| Proxy | layers 1 to 3 | Bevy, `registries`, each crate of layer 4 and higher |
| Bot | the client without rendering | `wgpu`, `bevy_render`, `bevy_window`, `winit` |
| Minigame server | the engine with its own rules, the flat generator, and the vanilla plugins that it names | each crate `vanilla_*` that it does not name; the noise generator, the features and the structures of world generation |
| Online world map | world data and meshing | `network`, `tokio`, each crate of layer 5 and higher |
| Model and structure viewer | layers 1, 2, 4 and 7 | `network`, `tokio`, each crate of layers 5 and 6 |
| Kernel caller | one kernel as a library call | Bevy, `tokio` |
| Anti-cheat | a server whose plugin reads the packets of a client, checks them, and writes the input messages itself | the stock decode crate of each packet that the plugin checks |

Names in this table drop the prefix `mcrs_minecraft_`. The profile "Second edge" is refused until
a server with a network edge that is not the Java edge exists.

### The profile test

A part passes the profile test when each of these conditions is true.

1. The profile is a row of the table. An RFD does not invent a user.
2. The part is complete for the profile. The pull request states, in one sentence, the work that
   the profile does with the part and the lower crates.
3. The rest holds a cost of the column "It refuses", and the part does not hold it.
4. Before the cut, a search of the `use` lines of the part shows condition 3. After the cut, the
   stand-alone tree of the part shows it.
5. The pull request adds one row to `crates/profiles.json`. The row keeps the cut true.

A difference in a dependency that the table does not refuse does not pass.

### The layer test

A set of files moves to a lower layer when each of these conditions is true.

1. No file of the set uses a dependency of the layer of its crate. For a crate of layer 5 or
   higher, the dependency is Bevy. For a crate of layer 3, it is `tokio`.
2. No file of the set names an item of a file outside the set.
3. No file of the set names a workspace crate whose stand-alone tree holds that dependency.
4. The set has an entry point: a function or a type that a caller uses without the rest.
5. The set goes to the crate that owns its concept. When no such crate exists, the set
   becomes a crate only when it holds one model or one kernel, not one helper.

The witness is the layer rule itself. The check after the move is the stand-alone tree of the
new crate: it does not hold the dependency of condition 1.

### The tests of a cut by a user

- A part has a user of its own when one production crate or one profile row builds with the part
  and without the rest. When the part depends on the rest, the test is the opposite: a user
  builds with the rest and without the part.
- With no edge between two parts, a witness on one side is enough.
- A claim of reuse for three parts or more needs a witness for each pair of parts.
- A dependency of the upper part is its own only when a user builds with the lower part and
  without the upper part.
- A part can depend on the rest, or the rest on the part, never both.

## The checks

These commands stay from RFD 14 and RFD 26.

- The crates whose build holds `<crate>`:
  `cargo tree -i <crate> -e normal --prefix none | cut -d' ' -f1 | sort -u`. Do not omit
  `-e normal`, because without it the list holds the dev-dependencies.
- The stand-alone tree of a crate, which measures the cost that a user pays:
  `cargo tree -p <crate> -e normal --prefix none --config 'resolver.feature-unification="selected"'`.
  A plain `cargo tree` gives the unified tree of the workspace, because `.cargo/config.toml` sets
  `feature-unification = "workspace"`. The unified tree is not the measure of a cost.
- The profile check of `xtask` reads `crates/profiles.json`. It fails when the stand-alone tree of
  the root crate of a row holds a dependency that the row refuses. A crate that cites a profile as
  its user adds a row.

## The crates that exist

Proposed. No mass merge follows this RFD. A crate is evaluated again when a change touches it for
another reason, or when an issue proposes a merge. Each merge is one issue and one pull request,
with the reasons and the evidence of this RFD.

Many RFDs apply RFD 14 or RFD 26 to a crate: RFDs 5, 12, 15 to 18, 20 to 24, 27, 29, 30 and 33
to 50. A published or committed RFD among them stays as a record. Some of them are in
prediscussion or discussion, such as RFDs 5, 15, 16, 17 and 20. Such an RFD drops each goal of 15
entries and each "no exception" when a change next touches it. A step of any of them that is not
done continues only when a reason of this RFD holds for it. A step that only lowers a count does
not continue.

## The determinations of RFD 14

| Determination | Result | Reason |
|---|---|---|
| 1. At most 15 entries in `src/` | Changed | A signal for review (determination 2 of this RFD). |
| 2. Each part of a split has a dependency of its own or a user of its own | Changed | A part that only lowers a count is still not a crate. The two tests become the evidence for two reasons of the table, not the only gate. |
| 3. No exception exists | Dropped | No count gate remains to except from. RFD 2 forbids an exception that an agent adds, and gives the procedure for a conflict. |
| 4. The crate map of the groups A to I | Record | Some of its cuts are done. A cut that is not done follows "The crates that exist". |
| 5. The sub-group directories | Kept for the directories that exist | The planned moves of `crates/wire` that did not happen are dropped: their only reason was the count. |
| 6. New designs for the loot crate and the command graph crate | Record | RFD 16 and RFD 15 hold them. |
| 7. The text split of RFD 12 fails the meaning rule | Record | RFD 21 holds the result. |
| 8. The tests read the full normal dependency tree, not the manifest | Kept | A user that gets the rest through another crate pays for it. |
| 9. A type that one other file names lives in that file | Changed | A default of "Inside a crate": a detail of one user lives with it, and a type with its own invariants keeps its file. |
| 10. Generated key files live in `<domain>_key` crates | Kept | A key crate with one reader beside the catalogue is a candidate for a merge by the signals. |
| 11. The generator writes no file and no item without a reader | Kept | |
| 12. `Registries` gets a builder before a cut | Changed | The builder stays the design of RFD 20. The order of work for a cut ends, because no cut is required. |
| 13. A cut has a meaning when a production crate takes the lower part alone | Kept | It is the evidence of independent reuse. |
| 14. With no edge between two parts, a witness on one side is enough | Kept | "The tests of a cut by a user". |
| 15. A cut into three parts needs a witness for each pair | Kept | For a claim of reuse. A part with another reason gives the evidence of that reason. |
| 16. An own dependency of the upper part needs a user of the lower part alone | Kept | An isolation that no user escapes spares nothing. |
| 17. The placement rule runs one pass and counts parameters and results | Dropped | It is a mechanic of a count. "Inside a crate" replaces it. |
| 18. A leaf crate has no user; a binary over the count splits into programs | Changed | A leaf crate has no user: kept. The split by the count is dropped. A program splits when its programs have different dependency sets that matter to somebody. |
| 19. A test scene or a fixture leaves `src/` | Kept | Test code is not library code. |
| 20. Reading A: a move makes no lint finding; a file size gives no bound | Dropped | A move only to clear a lint is refused by RFD 2, and the size of a file matters to a reader. |
| 21. Reading B: a type with derives only lives in its one holder | Changed | A default of "Inside a crate", not a rule. |
| 22. Reading C: an impl goes into the file of its type; a function that one file calls goes into that file | Changed | The impl part is kept. The function part becomes the default "a step of one caller", and an operation of a type stays with the type. |
| 23. Reading D: the target of a `Deref` is a result | Dropped | It extends determination 9 as a count. The cohesion default covers a wrapper and its target. |
| 24. A small crate is allowed when it is a shared dependency with one real abstraction; no crate for one helper | Kept | It is the reason "independent contract". A helper lives in the crate that owns its concept, not in a copy. |
| 25. A crate of `tools/` is not a witness | Kept | A tool is outside the layers and does not show reuse of a library. |
| 26. A set that a user takes whole needs no witness for a cut inside it | Changed | Such a set is one crate of any size unless a reason holds ("A set that a user takes whole"). |
| 27. `item_shape` splits into the shape and its codecs | Record | Carried out: `mcrs_minecraft_item_shape` and `mcrs_minecraft_item_shape_codec` exist. |

The other parts of RFD 14 have these results.

- The crate rule of section "Proposal", items "Count", "Meaning" and "No exception": replaced by
  this RFD.
- The check commands and the correction of the maintainer: kept in "The checks".
- The texts that change, the migration steps and the order of the groups: records. A later change
  aligns `AGENTS.md`, the skill `rust-style` and the review skill with this RFD.
- Open question 6, the order of the 35 crates outside the groups: dropped, because no cut is
  required.
- Open question 9 for `examples/`: RFD 26 answered it, and the answer is kept below.

## The determinations of RFD 26

| Determination | Result | Reason |
|---|---|---|
| 1. The cost of a part is measured in the stand-alone tree of the crate that the user takes | Kept | "The checks". |
| 2. The profile "Kernel caller" is accepted; the profile "Second edge" is refused | Kept | "The profiles". No user of a second network edge exists. |
| 3. The profile check of `xtask` is the required proof of a profile witness | Kept | |
| 4. `item_component` gets its own RFD | Record | RFD 30 holds it. |
| 5. `worldgen_structure_place` is not cut without a refused cost | Record | RFD 48 replaced it. |
| 6. The Bedrock crates are not wired first | Record | The Bedrock crates left the workspace, as leaf rule 3 says. |
| 7. `locate` stays a feature of the crate of the world commands | Kept | |
| 8. The same criteria apply to the other crates of the baseline | Dropped | No baseline of findings remains to process. |

The other parts of RFD 26 have these results.

- The principle "A crate boundary is a place where one named user stops paying": kept. It is the
  first two reasons of the table.
- Step 1, placement: replaced by "Inside a crate".
- Step 2, the feature test: kept as the evidence of the reason "distinct feature configuration".
  A feature that exists only to hide code from a check is refused.
- Step 3, the layer test and its five conditions: kept in "The layer test", as the evidence of
  the reason "a useful direction of dependencies".
- Step 4, the profile test and the table of profiles: kept in "The profile test" and "The
  profiles", with the rows that the notes from RFD 37 and RFD 43 changed.
- Step 5, the order of cuts from the top down: dropped, because no cut is required.
- Step 6, "a crate that no step cuts has a defective design": dropped. Such a crate stays one
  crate.
- The plugin rule: kept. A plugin is a crate only when a reason holds. Then the shared
  components, resources and messages are the lower part, and no sibling plugin crate depends on
  another.
- Leaf rule 1, a program: kept. A binary holds `main`, the assembly of plugins and the plugins
  that only a program owns.
- Leaf rule 2, a tool: kept with the change of determination 18 above.
- Leaf rule 3, a library that no crate uses yet: kept. Wire it to a planned user, name a profile,
  or remove it. A library with a specification and no planned user leaves the workspace, and its
  specification stays.
- The answer to open question 9 of RFD 14: kept. A crate of `examples/` is not a witness, but it
  can be the root crate of a profile row.
- "The known gap of the lint", a module behind a feature that the lint does not count: obsolete
  for a gate. The signal of 15 entries counts with `ls`.
- The criteria not chosen: a unit struct as a name space, a merge of files or a submodule
  directory are still refused as a means to satisfy a count. A submodule directory that a module
  with submodules needs is allowed.

## Options not chosen

- **Keep the gate of 15 and add exceptions.** Each exception is a second rule, and the list grows.
  The exceptions of RFD 14 show that.
- **Raise the limit.** A different number keeps a count as the gate.
- **Merge the crates of the cuts back at once.** One large change mixes many decisions and gives
  the reviewer no reason for each. A merge by issue keeps each decision visible.
- **Amend RFD 14 with a note.** The direction reverses, so RFD 1 asks for a new RFD.

## Open questions

1. Do determinations 20 to 27 of RFD 14 and the determinations of RFD 48, which a coordinator
   agent recorded, keep the results that this RFD gives them? The maintainer confirms or changes
   each one.
2. The rule of `AGENTS.md` that the files of a crate sit flat in `src/` conflicts with "a module
   with submodules is a directory". This RFD proposes the directory. The later change of the agent
   texts follows the answer.
3. Do the other count lints of `deslop-please`, such as `long-file` and `shallow-module`, also
   become signals?

## What would reopen this

- A crate that a reason of this RFD justifies, and that a reviewer calls a split by count.
- Merges by the signals that make the build of a named user pay for a cost that it refused.
- A rule of this RFD that costs more work to comply with than the value that it gives to users.

## Objections

The review pass of RFD 1 has not run. A second agent that did not write this RFD reads it before
the maintainer publishes it. Its objections go here.

## References

- RFD 1: Requests for Discussion. `docs/rfd/0001-requests-for-discussion.md`.
- RFD 2: Mission, principles and values. `docs/rfd/0002-mission-principles-values.md`.
- RFD 14: The crate rule and the sub-group directories of a layer.
  `docs/rfd/0014-crate-rule-and-layer-groups.md`.
- RFD 20: A builder for `Registries`. `docs/rfd/0020-registries-builder.md`.
- RFD 26: The cut criteria for a crate that has no witness. `docs/rfd/0026-crate-cut-criteria.md`.
- RFD 48: The placers and the structure families. `docs/rfd/0048-worldgen-placer-cut.md`.
- `crates/profiles.json`, `xtask/src/debt.rs`.

## Status

2026-12-12: first text. The maintainer made determinations 1 to 6. The author measured the facts
at commit `3ce2a65d18`. The other points are proposed.
