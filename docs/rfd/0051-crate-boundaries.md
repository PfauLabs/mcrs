# RFD 51: Crate boundaries by capability

- Authors: andreypfau
- State: published
- Labels: crate, process
- Supersedes: RFD 14 (`docs/rfd/0014-crate-rule-and-layer-groups.md`), RFD 26
  (`docs/rfd/0026-crate-cut-criteria.md`)

This RFD says when code is a crate of its own, when two crates are one, and where code goes
inside a crate. It replaces the crate rule of RFD 14 and the cut criteria of RFD 26. RFD 1 has no
partial supersession. Thus this RFD restates each determination of the two RFDs that stays, and
gives the reason for each one that goes. Read this RFD before you add, cut or merge a crate.

The principle comes from RFD 2: "Independent capabilities, cohesive implementation". Section
"Determination" holds what the maintainer decided on 2026-12-12. Each other rule is the proposal
of the author, and the text marks it "Proposed". The maintainer rules on each proposed rule in
the review of the pull request. The pull request records each ruling in the text before the
merge, and the merge publishes this RFD. The merge needs a ruling on each proposed line and no
open question.

## Problem

RFD 14 made a count a check: at most 15 entries in `src/`, with no exception. It also asked for a
meaning test for each cut. When no cut passed the meaning test, both rules could not hold. Later
determinations added exceptions under other names. These were an order of work, a leaf without a
user, a small shared crate and a set that a user takes whole.

Agents moved code to satisfy the count. A crate became a unit of the count, not a unit of reuse.
Files that one reader must follow together went into different crates. A rule that gave the
count the force of a principle, and an undefined term "primary item", made each cut a duty. No
text said what a correct answer to the count is, and no text named the evasions.

The cost of a crate is real. Each crate adds a manifest, a public surface, a path that a reader
follows, and a rename when code moves. A count that crates satisfy does not measure that cost
or the benefit.

## Terms

Proposed. This RFD uses each of these words with one meaning only.

- **A cut** is the line between two crates that one crate gave, or that one change makes. To cut
  a crate is to make a cut.
- **A user** of a part is production code that exists and depends on the part. It is a crate of
  the workspace or the code of a project outside it.
- **A planned user** is a crate that an issue plans, when the maintainer accepted the issue. It is
  also a project outside the repository, with a link to its code that depends on mcrs.
- **A capability** is the work that a user does with a part and the crates below it. The part is
  complete for that work, as condition 2 of "The profile test" says.
- **Coupling.** A cut keeps its coupling when no user takes either side without the other side.
  A cut also keeps its coupling when one side answers the calls of the other side through a
  callback, a message or a key.
- **A lint** is a named kind of finding of a tool, such as `wide-directory` of `deslop-please`.
- **A check** is a command of the commit check or of CI that fails a change.
- **A production crate**, **a leaf crate**, **a witness** and **a profile** have the definitions
  of section "The tests of reuse".

## What is known

Each number comes from the command beside it. The first five rows ran at commit `3ce2a65d18`.
The last three rows ran at commit `21c64c9a42`, which has the same code.

| Fact | Value | Command |
|---|---|---|
| crate manifests under `crates/` | 372 | `find crates -name Cargo.toml -not -path '*/target/*' \| wc -l` |
| crates with exactly 15 entries in `src/` | 54 | the loop below |
| crates with 12, 13 and 14 entries | 22, 26, 31 | the loop below |
| crates with more than 15 entries | 4: 16, 16, 23 and 29 | the loop below |
| lines in `.deslop-please.allow` | the file does not exist | `ls .deslop-please.allow` |
| production crates whose normal tree holds `replication` and not `replication_codec` | 39 | the comparison below |
| production crates whose normal tree holds `nbt` and not `nbt_serde` | 4 | the comparison below, for `nbt` and `nbt_serde` |
| dependencies of `nbt_serde` that `nbt` does not have | `flate2` | the two manifests |

The loop is
`for d in $(find crates -name Cargo.toml -not -path '*/target/*' -exec dirname {} \;); do [ -d $d/src ] && ls $d/src | wc -l; done | sort -n | uniq -c`.

The comparison for a pair `A` and `B` is
`comm -23 <(cargo tree --workspace -i A -e normal --prefix none | grep -F "$PWD/crates/" | cut -d' ' -f1 | sort -u) <(cargo tree --workspace -i B -e normal --prefix none | grep -F "$PWD/crates/" | cut -d' ' -f1 | sort -u) | grep -vx A`.
The filter on `$PWD/crates/` leaves out the fixture crates, the examples and the other crates outside
`crates/`. The last filter leaves out `A`. Run at commit `32be33406a`, the pair `mcrs_minecraft_replication` and
`mcrs_minecraft_replication_codec` gives 39, and the pair `mcrs_minecraft_nbt` and `mcrs_minecraft_nbt_serde` gives 4.

54 crates have exactly 15 entries, and the lint sees no crate above 15. Thus the count is a
target, not a natural property of the code. The four crates above 15 pass the check because the
lint counts differently from `ls`. `mcrs_minecraft_worldgen_feature` (29) is under
`crates/data/feature/`, which no glob of `members` in the root `Cargo.toml` names. Four modules
of `mcrs_minecraft_network` (23) are behind a feature. `mcrs_minecraft_render_frame` and
`mcrs_minecraft_gui_render` (16 each) hold a shader file, which is not Rust.

`xtask/src/debt.rs` runs `deslop-please` 0.2.0 and fails when it reports any finding. The lint
`wide-directory` reports a directory with more than 15 members. Thus the count is a check of the
commit and of CI today.

The profiles of RFD 26 are proxy, bot, kernel caller, minigame server, online world map, model
and structure viewer, and anti-cheat. `xtask` has no check of them.

## Determination

The maintainer decided these points on 2026-12-12.

1. **This RFD supersedes RFD 14 and RFD 26.** It restates each of their determinations that
   stays. It is published with the pull request that adds it.
2. **`src/` stays flat, and the limit of 15 entries stays a check.** The lint `wide-directory`
   fails the commit check and CI.
3. **The lints `long-file` and `shallow-module` stay checks.**
4. **The evasions of the count are refused.** A subdirectory of `src/` is an evasion. A module
   behind `cfg`, a merge of files and a cut of a crate are evasions when the change would not
   happen without the count.
5. **The answer to a 16th entry is a redesign.** Section "A 16th entry" gives the steps. When no
   correct design exists, the agent gives the conflict to the maintainer with the evidence and the
   options. Only the maintainer grants an exception.
6. **A crate exists for a reason that a person can check.** Section "When code is a crate" gives
   the reasons that are allowed and the reasons that are not sufficient.
7. **A user that does not exist yet justifies a crate only when it is a planned user.** The pull
   request or the RFD names it.
8. **A merge of crates is not a merge of files.** Modules keep the responsibilities apart inside
   the merged crate.
9. **A determination is made by a person, as RFD 1 says.** An agent can make a choice inside
   a published determination. It does not make a new determination for the maintainer.
10. **Determinations 20 to 27 of RFD 14 and the rules that RFD 48 recorded are proposals.** Each
    one is on its own line in this RFD, and the maintainer rules on each line.
11. **A merge that gives more than 15 entries starts a new design.** When two crates would merge
    into more than 15 entries, the design of both crates is wrong. The count never keeps the old
    cut. Section "The signals for a merge" gives the steps.

## When code is a crate

### The reasons that are allowed

A crate is a unit of reuse, of dependency management and of compilation. A new crate, or a cut
of a crate that exists, names one of these reasons. The pull request gives the evidence.

| Reason | Evidence |
|---|---|
| A user takes a capability without the rest | A user or a profile row builds with the part and without the rest. Section "The checks" gives the commands. |
| The cut keeps a dependency out of a user | The stand-alone tree of a user of the part does not hold the dependency. A profile refuses the dependency, or a measurement shows its compile time. |
| The code builds for a target that the rest does not | The crate builds for that target, such as `wasm32` or `no_std`, and a user or a planned user needs that target. |
| A user replaces or removes the implementation | The pull request names a user or a planned user that leaves the crate out. |
| The cut holds `unsafe` code or a foreign interface | The `unsafe` or FFI code is in the crate, and the rest has none, and a user or a planned user needs that isolation. |
| The cut gives a measured gain in compile time | A clean build and an incremental build, before and after, with the command. The gain is in the build of a user, and the maintainer accepts its size. |
| The cut keeps the direction of the layers | The part passes "The layer test". |
| Several crates share a contract | Two or more crates that existed before the cut use the contract. The contract holds its invariants without the code of its users. |
| The cut breaks a cycle of `registry_catalog` | The cycle, shown by `cargo tree`. |

Proposed: the table and the rule for any other reason. The first text of this RFD had a row for a
heavy dependency and a row for a feature configuration. The table joins them, and section "A
feature or a crate" gives the choice between a feature and a crate. Any other reason is a new
determination. The maintainer accepts it before the crate exists.

### The reasons that are not sufficient

Each of these, alone, does not justify a crate.

- A new type.
- "One responsibility". A file of the crate holds a responsibility.
- A large file. A file over the limit of `long-file` divides into files by concept, inside the
  crate.
- Use by several crates. Shared use justifies a crate only as a contract, as the table says.
- A lint finding that the cut removes.
- A reuse that has no user and no planned user.
- Symmetry with other crates.
- A smaller context for an agent.
- Proposed: a saving of concepts for a user. Concepts to learn are a factor. They count for a cut
  only through a user that the first reason names.

### A planned user

Proposed. A user that does not exist yet justifies a crate only as a planned user, as section
"Terms" defines it. A planned user counts for a crate as a user does. The pull request or the RFD
names it.
"A proxy could use it" is not a planned user. A profile row is a witness, not
a planned user. A planned user does not count for a second mechanism, as "One way to do one
thing" of RFD 2 says.

### A feature or a crate

Proposed. An optional dependency enters the code in one of two forms.

- A feature, when the code that uses the dependency is derives, impls of a trait of the
  dependency, or one function. The feature `bevy` that `AGENTS.md` limits to derives is an
  example. The feature `locate` of the crate of the world commands is another.
- A crate, when the code that uses the dependency is more than one function. The feature of the
  old crate becomes an optional dependency on the new crate. This is step 2 of RFD 26.

A module behind a feature counts as an entry of `src/`. A feature never hides code from a check.

The pair `nbt` and `nbt_serde` gets this result. `nbt` already depends on `serde`, and `nbt_serde`
adds only `flate2`. Thus the cut keeps no dependency out of a user, except the compression. The
cut stands only by the first reason: four production crates take `nbt` without `nbt_serde`. An
issue states the capability that each of them takes. When none takes a capability, the issue
merges the two crates.

### The factors

Proposed. A reviewer who decides on a cut weighs these factors. No factor decides alone, and no
numeric score combines them.

- The cost for each user: dependencies, compile time and concepts to learn.
- Cohesion: whether the parts are understood, used and changed together.
- Encapsulation: whether the cut makes an internal item public.
- The public surface: the items and paths that a user must know.
- Maintenance: manifests, renames, documentation and the review of moves.
- Navigation: the path that a reader follows to understand one behaviour.

### The signals for a merge

Proposed. These signals suggest that two crates are one. No signal alone decides. A merge names
the signals that hold.

- Each user takes the two crates together, and changes touch both.
- The cut keeps its coupling.
- The cut makes internal items of one crate public for the other.
- One crate exists only to serve the other.
- A type and the operations that keep its invariants are in different crates.
- The cut keeps no dependency out of a user.
- The cut gives no measured gain in compile time.
- The cut makes the API more complex for a user.
- The cut adds an abstraction, such as a trait or a callback, that has no value beside the cut.

A merge of crates is not a merge of files. The merged crate keeps one file for each
responsibility. The merged crate obeys the check of 15 entries, as each crate does.

When two crates would merge into more than 15 entries, the design of both crates is wrong.
Examine both crates and their users again. Cut the code again into new crates by capability, each
with a reason of the table. The count never keeps the old cut.

The pair `replication` and `replication_codec` gets this result. 39 production crates take
`replication` without `replication_codec`, so the first reason can hold. The codec adds no
dependency that a profile refuses. The audit of #1263 states the capability of the 39 users, and
it weighs the signals.

### The layer rule outranks a merge signal

Proposed. A merge never puts code without Bevy into a crate with Bevy. A merge never puts code
without `tokio` into a crate with `tokio`. This holds also when each user takes both crates.
"Logic lives in crates that do not need Bevy" is a principle of RFD 2, and a merge signal is only
a signal. Thus a kernel crate and the crate of its Bevy plugin stay two crates.

### A set that a user takes whole

RFD 2 calls some parts of mcrs taken whole, such as the vanilla world generator. Such a set is
one capability. The witness test does not apply inside such a set, so the first reason of the
table gives no cut inside it. Another reason of the table can give a cut. Each crate of the set
obeys the check of 15 entries. When the set does not fit, section "A 16th entry" applies. This
answers question 1 of RFD 48.

A merge inside such a set gives the same evidence as a cut by the row "The cut gives a measured
gain in compile time" of the table: a clean build and an incremental build, before and after,
with the command. A merge makes a larger unit of compilation, and that unit can be the last step
before the link. The clean build is the median of three cold builds of the top crate with
`cargo build --timings`, with the start time of the merged crate. The incremental build is one
edit of a private function, with the crates that rebuild and the seconds. The builds run on a
machine with no other load.

A cut that RFD 48 already made stays until the audit of #1263 evaluates it again. The placer
crates `worldgen_feature_place`, `worldgen_tree_place`, `worldgen_underground_place` and
`worldgen_vegetation_place` hold one capability. The audit evaluates their merge, with the
evidence of compile time above.

## Inside a crate

Code has four levels: an item, a file, a crate and the workspace. `src/` is flat, so each file of
`src/` is one module. Each level above an item is a separate decision with its own reasons.

The maintainer decided the first rule. The other rules are proposed. They replace the placement
rules of RFD 14 and step 1 of RFD 26. They are defaults of cohesion, not counts.

- **`src/` is flat.** A module is one file, and no directory holds submodules.
- **A file holds code that a reader follows together.** A file has the name of the concept that
  it holds. When one type is that concept, the file has the name of the type.
- **The term "primary item" is dropped.** It had no definition, and readings counted functions,
  types and impls in different ways. Thus the rule "three primary items is three files" ends.
  Three types of one concept can share one file. Three unrelated concepts are three files.
- **An impl stays with its type.** An inherent impl and a trait impl for a type of the crate go
  into the file of that type. A trait impl for a type without a file in the crate, such as
  `Option` or `Vec`, stays with the trait. This keeps determination 4 of RFD 20.
- **A function that is a step of one caller lives with that caller.** A function that is an
  operation of a type, such as a constructor, lives with the type, also when only one file calls
  it.
- **A type lives with its one caller file, unless a reader can follow it without the code of
  that file.** Then the type keeps its own file.
- **A trait that a crate defines has one of two reasons.** A generic bound names it, and
  two types of production code implement it, or one type does and a planned user implements it.
  Or its `Self` type is in another crate. An
  impl for a type of a test is not a reason. Without a reason, the methods of the trait are an
  inherent impl.
- **A move ends each abstraction and each name that loses its reason.** When code moves and an
  abstraction or a name loses its reason, the same change removes the abstraction or corrects
  the name.

## A 16th entry

The lint `wide-directory` of `deslop-please` counts the entries of a directory. It fails the
commit check and CI when a directory holds more than 15 entries. `xtask/src/debt.rs` runs it,
and it allows no finding.

### The evasions

The maintainer named these evasions. Each one lowers the count and keeps the design.

- A subdirectory of `src/`.
- A module behind `cfg`, such as a feature, when the change would not happen without the count.
- A merge of files whose code a reader does not follow together.
- A cut of a crate that would not happen without the count.

These are evasions too.

- An inline `mod` block and a `#[path]` attribute.
- Any change that lowers a count and keeps the design.
- A wrapper or a forwarder that exists only to pass a lint.

An inline `mod` block that exists for a count ends in one of two forms. The test is a question:
does a reader of the caller file need the module beside the code that calls it? When the answer
is yes, the module folds into the caller file. When the answer is no, the file stays, and each
inline module becomes a type of its concept. The bind group modules of the render crates get this
test. A bind group module folds into the file of the pass that uses it, or it becomes a typed bind
group. In a typed bind group, the binding indices are associated constants, and the layout and
the entries are inherent methods of the type. A unit struct that only holds the old names is a
name space in disguise, so it is not an answer. The count of the file never decides the form.

The answer to a `shallow-module` finding is a merge of the module into its caller, or a deeper
interface.

### The redesign

These steps are the answer to a 16th entry. Do them in this order.

1. State the capability that the crate gives, and how its users use it.
2. Delete the code that no user needs.
3. Merge files by cohesion. Two files become one only when a reader follows their code together.
4. Move code to the crate that owns its concept.
5. Cut a new crate only for a reason of the table, with its evidence.
6. When no step gives a correct design, stop. Follow "Architecture before metrics" of RFD 2.
   Give the maintainer the entries, the capability, each step that you tried and why it fails.
   Give the options with a recommendation.

### An exception

Only the maintainer grants an exception. An agent never adds one.

Proposed. An exception is a determination of the maintainer, in an RFD or in the Decision of an
issue. It names the crate, the lint, the reason and the change that ends the exception. The check
of `xtask` allows no finding today. Thus the first exception also changes that check, in a change
that the maintainer approves.

### The crates above 15 today

The count of the check is the count of `ls <crate>/src`. A lint that counts less has a defect. A
file that is not Rust, such as a shader, counts as an entry. The four crates of section "What is
known" are thus findings of the check. Each one gets the redesign in the audit of #1263. For
`worldgen_feature`, no glob of `members` names its directory. For `network`, the cause is a set
of modules behind a feature.

A shader stays in `src/`. The macro `embedded_asset!` of `bevy_asset` 0.20.1 removes the prefix
`src` from the path of an embedded asset by default, and each shader loads by a path relative to
its Rust file. A move of a shader out of `src/` only lowers the count, so it is an evasion. A
directory `src/shaders/` holds no Rust module, so the rule "`src/` is flat" does not apply to it.
It is one entry, as `ls` counts it. A move of shaders into it gives one layout for the shaders of
a crate. It is not an answer to a 16th entry.

For `render_frame` and `gui_render`, the redesign merges files by cohesion. Each merge names the
concept that the merged code shares. A merge of types only because each one is small, such as
one file of settings, is the evasion "a merge of files whose code a reader does not follow
together". When no merge names a concept, step 6 of "The redesign" applies.

The count of crates in a directory under `crates/` is the same check. A sub-group directory under
`crates/` is not an evasion, because it holds no code. It groups the crates of one domain, as
determination 5 of RFD 14 says.

## The tests of reuse

These definitions and tests stay from RFD 14 and RFD 26. They are the evidence for the reasons
"a user takes a capability without the rest" and "the cut keeps the direction of the layers".

### Definitions

- **A production crate** is a crate under `crates/` that is not a fixture crate.
- **A leaf crate** has no user. A binary and a top plugin are leaf crates.
- **A witness** of a cut is a production crate that builds with one part and without the other.
  Its normal dependency tree holds the one part and does not hold the other. A dev-dependency
  does not count. A crate of `tools/` is not a witness. A crate of `examples/` is not a witness,
  but it can be the root crate of a profile row.
- **A profile** is a kind of program with the costs that it refuses. A profile row names a
  profile, a root crate and the dependencies that the tree of that crate must not hold. The row
  makes the profile a witness, as a production crate is.

### The profiles

| Profile | It builds | It refuses |
|---|---|---|
| Proxy | layers 1 to 3 | Bevy, `registries`, each crate of layer 4 and higher |
| Bot | the client without rendering | `wgpu`, `bevy_render`, `bevy_window`, `winit`, `wtransport` |
| Minigame server | the engine with its own rules, the flat generator, and the vanilla plugins that it names | each crate `vanilla_*` that it does not name; the noise generator, the features and the structures of world generation |
| Online world map | world data and meshing | `network`, `tokio`, each crate of layer 5 and higher |
| Model and structure viewer | layers 1, 2, 4 and 7 | `network`, `tokio`, each crate of layers 5 and 6 |
| Kernel caller | one kernel as a library call | Bevy, `tokio` |
| Anti-cheat | a server whose plugin reads the packets of a client, checks them, and writes the input messages itself | the stock decode crate of each packet that the plugin checks |

Names in this table drop the prefix `mcrs_minecraft_`. The profile "Second edge" is refused until
a server with a network edge that is not the Java edge exists.

The maintainer added `wtransport` to the row "Bot" on 2026-12-13, with the approval of the four
new network crates of RFD 53. In production code, only the WebTransport listener of the server
uses `wtransport`. The refusal ends when a native client dials a server over WebTransport.

### The profile test

A part passes the profile test when each of these conditions is true.

1. The profile is in the table "The profiles". Only the maintainer adds a profile to the table.
2. The part is complete for the profile. The pull request states, in one sentence, the work that
   the profile does with the part and the lower crates.
3. The rest holds a cost of the column "It refuses", and the part does not hold it.
4. Before the cut, a search of the `use` lines of the part shows condition 3. After the cut, the
   stand-alone tree of the part shows it.
5. The pull request states the profile row and shows the stand-alone tree of the root crate. No
   automatic check keeps the cut true.

A difference in a dependency that the table does not refuse does not pass.

### The layer test

Proposed. A set of files can move to a lower layer when each of these conditions is true.
The test permits the move. It does not require it.

1. No file of the set uses a dependency of the layer of its crate. For a crate of layer 5 or
   higher, the dependency is Bevy. For a crate of layer 3, it is `tokio`.
2. No file of the set names an item of a file outside the set.
3. No file of the set names a workspace crate whose stand-alone tree holds that dependency.
4. The set has an entry point: a function or a type that a caller uses without the rest.
5. The set goes to the crate that owns its concept. When no such crate exists, the set becomes a
   crate only when it holds one model or one kernel, not one helper.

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
- No check of `xtask` reads the profile rows. A crate that cites a profile as its user states the
  row in the pull request and shows the stand-alone tree.

## The crates that exist

No mass merge follows this RFD. A crate is evaluated again when a change touches it for another
reason, or when an issue proposes a merge.

The audit of #1263 is such an issue. It covers findings only: a directory above 15 entries, an
evasion of section "The evasions", test code in `src/`, and code that no user needs. It also
covers the crates of section "The rulings of the audit". A merge that has no finding waits for a
change that touches the crate. In the audit, one merge or one cut is
one commit, and the commit gives its signals and its evidence. #1263 holds the checklist. An
item that reaches step 6 of "The redesign" leaves the pull request of the audit, and #1263
records it. After the audit, each merge is one issue and one pull request again, with the
reasons and the evidence of this RFD.

Many RFDs apply RFD 14 or RFD 26 to a crate. They are RFDs 5, 12, 15 to 18, 20 to 24, 27, 29,
30 and 33 to 50. A published or committed RFD among them stays as a record. Some of them are in
prediscussion or discussion, such as RFDs 5, 15, 16, 17 and 20. Such an RFD drops each step whose
only reason is a count, when a change next touches it. A step of any of them that is not done
continues only when a reason of this RFD holds for it.

### The rulings of the audit

The maintainer ruled on these crates on 2026-12-13.

- `recipe` stays a crate until the Decision of #209 names its users. A merge now and a cut after
  #209 would break a public path two times.
- `instrument` stays a crate until an edit of RFD 46 moves the owner of its value. A merge comes
  in the same commit as that edit.
- `decorated_pot_pattern_key`, `decorated_pot_pattern`, `banner_pattern` and
  `block_transformer` merge into `game_registries`. The merge makes an edit of their code rebuild
  each dependent of `game_registries`. Thus the commit gives the incremental build before and
  after the merge: the crates that rebuild and the seconds. `game_registries` obeys the check of
  15 entries after the merge.
- `vanilla_block_drops` stays a crate only when its profile row passes conditions 2 to 4 of "The
  profile test" on a stand-alone tree. The audit shows the tree before it keeps the crate. When a
  condition fails, the row is an invented witness, and the crate merges by the signals of this
  RFD.

## The determinations of RFD 14

| Determination | Result | Reason |
|---|---|---|
| 1. At most 15 entries in `src/` | Kept | Determination 2 of this RFD. |
| 2. Each part of a cut has a dependency of its own or a user of its own | Proposed: Changed | A part that only lowers a count is still not a crate. The two tests are the evidence for two reasons of the table, not the only test. |
| 3. No exception exists | Changed | Only the maintainer grants an exception, in the form of section "An exception". |
| 4. The crate map of the groups A to I | Record | Some of its cuts are done. A cut that is not done follows "The crates that exist". |
| 5. The sub-group directories | Proposed: Kept for the directories that exist | The planned moves of `crates/wire` that did not happen are dropped: their only reason was the count. |
| 6. New designs for the loot crate and the command graph crate | Record | RFD 16 and RFD 15 hold them. |
| 7. The text cut of RFD 12 fails the meaning rule | Record | RFD 21 holds the result. |
| 8. The tests read the full normal dependency tree, not the manifest | Kept | A user that gets the rest through another crate pays for it. |
| 9. A type that one other file names lives in that file | Proposed: Changed | A default of "Inside a crate": a type keeps its own file when a reader can follow it without the code of its user. |
| 10. Generated key files live in `<domain>_key` crates | Proposed: Changed | A key crate exists only to break a cycle of `registry_catalog`. Otherwise the keys live in the crate of their domain. |
| 11. The generator writes no file and no item without a reader | Kept | |
| 12. `Registries` gets a builder before a cut | Proposed: Changed | The builder stays the design of RFD 20. The order of work for a cut ends, because a count never requires a cut. The answer to a 16th entry is the redesign. |
| 13. A cut has a meaning when a production crate takes the lower part alone | Kept | It is the evidence of independent reuse. |
| 14. With no edge between two parts, a witness on one side is enough | Kept | "The tests of a cut by a user". |
| 15. A cut into three parts needs a witness for each pair | Kept | For a claim of reuse. A part with another reason gives the evidence of that reason. |
| 16. An own dependency of the upper part needs a user of the lower part alone | Kept | An isolation that no user escapes spares nothing. |
| 17. The placement rule runs one pass and counts parameters and results | Proposed: Dropped | It is a mechanic of a count. "Inside a crate" replaces it. |
| 18. A leaf crate has no user; a binary over the count becomes several programs | Proposed: Changed | A leaf crate has no user: kept. A binary with a 16th entry gets the redesign, as each crate does. It becomes two programs only when the programs have different dependency sets. |
| 19. A test scene or a fixture leaves `src/` | Kept | Test code is not library code. |

An agent recorded determinations 20 to 27 for the maintainer, and RFD 1 does not allow that.
Each line below is a proposal, and the maintainer rules on each one. The text of RFD 48 holds
until the ruling. A line that the maintainer accepts as Dropped or Changed supersedes the matching
text of RFD 48, and this RFD records the ruling.

| Determination | Result | Reason |
|---|---|---|
| 20. Reading A: a move makes no lint finding; a file size gives no bound | Proposed: Dropped | A move only to clear a lint is an evasion. The lint `long-file` bounds the size of a file. |
| 21. Reading B: a type with derives only lives in its one holder | Proposed: Changed | A default of "Inside a crate", not a rule. |
| 22. Reading C: an impl goes into the file of its type; a function that one file calls goes into that file | Proposed: Changed | The impl part is kept. The function part becomes the default "a step of one caller", and an operation of a type stays with the type. |
| 23. Reading D: the target of a `Deref` is a result | Proposed: Dropped | It extends determination 9 as a count. The cohesion default covers a wrapper and its target. |
| 24. A small crate is allowed when it is a shared dependency with one real abstraction; no crate for one helper | Proposed: Kept | It is the reason "several crates share a contract". A helper lives in the crate that owns its concept, not in a copy. |
| 25. A crate of `tools/` is not a witness | Proposed: Kept | A tool is outside the layers and does not show reuse of a library. |
| 26. A set that a user takes whole needs no witness for a cut inside it | Changed | The first reason gives no cut inside such a set. Each crate of the set obeys the check ("A set that a user takes whole"). |
| 27. `item_shape` becomes the shape and its codecs | Proposed: Record | Carried out: `mcrs_minecraft_item_shape` and `mcrs_minecraft_item_shape_codec` exist. |

The other parts of RFD 14 have these results.

- The crate rule of section "Proposal": the item "Count" is kept by determination 2. The items
  "Meaning" and "No exception" are replaced by this RFD.
- The check commands and the correction of the maintainer: kept in "The checks".
- The texts that change, the migration steps and the order of the groups: records. A later change
  aligns `AGENTS.md`, the skill `rust-style` and the review skill with this RFD.
- Open question 6, the order of the 35 crates outside the groups: dropped, because a count never
  requires a cut.
- Open question 9 for `examples/`: RFD 26 answered it, and the answer is kept below.

## The determinations of RFD 26

| Determination | Result | Reason |
|---|---|---|
| 1. The cost of a part is measured in the stand-alone tree of the crate that the user takes | Kept | "The checks". |
| 2. The profile "Kernel caller" is accepted; the profile "Second edge" is refused | Kept | "The profiles". No user of a second network edge exists. |
| 3. The profile check of `xtask` is the required proof of a profile witness | Removed | `xtask` has no profile check. The stand-alone tree is the proof. |
| 4. `item_component` gets its own RFD | Record | RFD 30 holds it. |
| 5. `worldgen_structure_place` is not cut without a refused cost | Record | RFD 48 replaced it. |
| 6. The Bedrock crates are not wired first | Record | The Bedrock crates left the workspace, as leaf rule 3 says. |
| 7. `locate` stays a feature of the crate of the world commands | Kept | "A feature or a crate". |
| 8. The same criteria apply to the other crates of the baseline | Proposed: Dropped | No baseline of findings remains to process. |

The other parts of RFD 26 have these results.

- The principle "A crate boundary is a place where one named user stops paying": kept. It is the
  first two reasons of the table.
- Step 1, placement: replaced by "Inside a crate".
- Step 2, the feature test: kept in "A feature or a crate". A feature that hides code from a check
  is an evasion.
- Step 3, the layer test and its five conditions: kept in "The layer test". It is the evidence
  of the reason "the cut keeps the direction of the layers".
- Step 4, the profile test and the table of profiles: kept in "The profile test" and "The
  profiles". The table has the rows that the notes from RFD 37 and RFD 43 changed.
- Step 5, the order of cuts from the top down. Proposed: dropped, because a count never
  requires a cut.
- Step 6, "a crate that no step cuts has a defective design". Proposed: changed. Such a crate
  gets the redesign of "A 16th entry". When no step gives a correct design, the conflict goes to the
  maintainer.
- The plugin rule. Proposed: kept. A plugin is a crate only when a reason holds. Then the shared
  components, resources and messages are the lower part, and no sibling plugin crate depends on
  another.
- Leaf rule 1, a program: kept. A binary holds `main`, the assembly of plugins and the plugins
  that only a program owns.
- Leaf rule 2, a tool. Proposed: kept with the change of determination 18 above.
- Leaf rule 3, a library that no crate uses yet: kept. Wire it to a planned user, name a profile,
  or remove it. A library with a specification and no planned user leaves the workspace, and its
  specification stays.
- The answer to open question 9 of RFD 14: kept. A crate of `examples/` is not a witness, but it
  can be the root crate of a profile row.
- "The known gap of the lint", a module behind a feature that the lint does not count: kept. The
  count is the count of `ls`, as "The crates above 15 today" proposes.
- The criteria not chosen: kept. A unit struct as a name space, a merge of files and a
  submodule directory stay refused as a means to satisfy a count.

## The rules that RFD 48 recorded

An agent recorded the determinations and the binding rules of RFD 48 for the maintainer.
Each line below is a proposal, and the maintainer rules on each one. Determinations 2 and 4 of
this RFD already decide four of the lines.

| Rule of RFD 48 | Result | Reason |
|---|---|---|
| No feature that hides code | Proposed: Kept | Determination 4 decides it. |
| No submodule directory as a workaround | Proposed: Kept | Determinations 2 and 4 decide it. |
| No merge of files only to lower a count | Proposed: Kept | Determination 4 decides it. |
| Each crate has at most 15 entries by `ls src \| wc -l` | Proposed: Kept | Determination 2 decides the limit. "The crates above 15 today" decides the count by `ls`. |
| No `#[allow]` or `#[expect]` to pass a lint | Proposed: Kept | RFD 2 allows an `#[expect]` only where a published rule allows it. No rule allows it to pass a lint of the count. |
| No change of the lint rule | Proposed: Changed | An agent proposes a correction of a lint, as step 5 of the procedure of RFD 2 says. The maintainer decides it. |
| No use of a blind spot of the lint | Proposed: Kept | A finding that the lint misses is still a finding. |
| No unit struct as a name space | Proposed: Kept | It is a module in disguise. |
| No crate for one helper | Proposed: Kept | Determination 24 of RFD 14. |
| No re-export shim | Proposed: Kept | RFD 2: a re-export of the old path is not a deletion. |
| No invented witness | Proposed: Kept | Condition 1 of "The profile test". |
| No API that is wider only for a test | Proposed: Kept | A test does not justify a public item. |
| Each new crate has a witness, measured now | Proposed: Changed | Each new crate names a reason of the table with its evidence. A witness is the evidence of the first reason. |
| A design that breaks a binding rule is wrong, and the design changes, not the rule | Proposed: Changed | The procedure of "Architecture before metrics" applies, and the maintainer decides a conflict. |
| Determination 1: answer (b) to question 1, and determination 26 of RFD 14 | Changed | "A set that a user takes whole" replaces it. |
| Determination 2: the two families are not cut as a pair | Proposed: Kept | A correct placement removes the witness, so the cut is a cut by count. |
| Determination 3: the order of rules that puts each placer file into a part | Proposed: Dropped | It places files to fit a count. The audit of #1263 evaluates the merge of the placer crates instead. |

## Options not chosen

- **Make the count a signal for review, not a check.** The first text of this RFD proposed it.
  The maintainer rejected it on 2026-12-12.
- **Allow a subdirectory of `src/` for a module with submodules.** The first text of this RFD
  proposed it. The maintainer rejected it on 2026-12-12.
- **Keep the exceptions of RFD 14 under other names.** An order of work, a leaf without a user
  and a set taken whole each acted as an exception. Each one was a second rule. This RFD gives
  one form of an exception, and only the maintainer grants it.
- **Raise the limit.** A different number does not remove the evasions.
- **Merge the crates of the cuts back at once.** One large change mixes many decisions and gives
  the reviewer no reason for each. A merge by issue keeps each decision visible.
- **Amend RFD 14 with a note.** The direction reverses, so RFD 1 asks for a new RFD.
- **A reason "the cut saves concepts".** Proposed for rejection. Concepts to learn are a factor
  for each user. A reason without a user lets an author justify any cut.

## Open questions

None.

## What would reopen this

- A crate that a reason of this RFD justifies, and that a reviewer calls a cut by count.
- Merges by the signals that make the build of a user pay for a cost that it refuses.
- A rule of this RFD that costs more work to comply with than the value that it gives to users.
- An evasion that the list does not name, in a change that passes the check.

## Objections

The review pass of RFD 1 read the first text on 2026-12-12. These are its strongest objections,
each with its answer.

- The first text had the state "discussion" and a section "Determination". RFD 14 and RFD 26
  already named it as the RFD that supersedes them. The answer: the maintainer publishes this
  RFD with the pull request that adds it, so the supersession starts at the merge.
- A reason "another concrete reason" and a future user that an agent names itself let an agent
  justify any crate. The answer: that row is gone, and any other reason is a new determination. A
  planned user needs an issue that the maintainer accepted, or a link to outside code.
- One word named a user that exists and a user that is planned. The answer: section "Terms".
- "A type that has its own invariants keeps its own file" brought back one file for each type.
  The answer: a type keeps its own file only when a reader can follow it without its user.
- No text said when a trait may exist, and an extension trait with one caller kept its trait
  under the first text. The answer: the trait rule of "Inside a crate".
- The layer test read as a duty. The answer: the test permits a move and does not require it.

These objections stand.

- A crate that the final program always takes with a second crate can still be a witness for a
  cut between the two. The 39 users of `replication` without `replication_codec` are such crates.
  The audit of #1263 weighs the factors.

A second pass read the revised text on 2026-12-12. Its objections are below, each with its
answer.

- The results of RFD 14 and RFD 26 that an agent recorded carried no mark. The answer: each such
  result is now "Proposed".
- A row of the table let an author justify a crate alone. The answer: each row names evidence that
  a person checks, and a user or a planned user where the row needs one.
- The trait rule let a generic with one instance pass. The answer: two types of production code
  implement the trait, or one type does and a planned user implements it.
- Coupling held for every dependency edge. The answer: a cut keeps its coupling only when no user
  takes either side without the other side.
- A merge that gives more than 15 entries had no rule. The answer: determination 11.
- A check could pass with an inline module, a `#[path]` attribute or a wrapper. The answer: "The
  evasions" names each of them.

## References

- RFD 1: Requests for Discussion. `docs/rfd/0001-requests-for-discussion.md`.
- RFD 2: Mission, principles and values. `docs/rfd/0002-mission-principles-values.md`.
- RFD 14: The crate rule and the sub-group directories of a layer.
  `docs/rfd/0014-crate-rule-and-layer-groups.md`.
- RFD 20: A builder for `Registries`. `docs/rfd/0020-registries-builder.md`.
- RFD 26: The cut criteria for a crate that has no witness. `docs/rfd/0026-crate-cut-criteria.md`.
- RFD 48: The placers and the structure families. `docs/rfd/0048-worldgen-placer-cut.md`.
- `xtask/src/debt.rs`.

## Status

2026-12-12: first text. The maintainer made six determinations. Its determination 2 was: "The
limit of 15 entries in `src/` is no longer a gate. It is a signal for review." The author measured
the facts at commit `3ce2a65d18`.

2026-12-12: second text, before the merge. The maintainer reversed the first determination 2:
`src/` stays flat, and `wide-directory`, `long-file` and `shallow-module` stay checks. The
maintainer named the evasions and the answer to a 16th entry, and decided to publish this RFD with
its pull request. Determination 7 says "a user that does not exist yet" for the words "a future
consumer" of the first text, as section "Terms" asks. The text applies the objections of the
review pass. The maintainer reviews this RFD in the pull request and rules on each proposed
line before the merge.

2026-12-12: third text, before the merge. The maintainer decided the rule for a merge that gives
more than 15 entries (determination 11) and closed open question 1. A second pass read the text.
The author marked each ruling of an agent as proposed and answered each objection of the pass.

2026-12-13: the maintainer ruled on the lines that the granularity audit of #1263 needs. The
rulings remove the mark "Proposed" from four paragraphs: "A set that a user takes whole", the
second list of "The evasions", "The crates above 15 today" and "The crates that exist". The other
lines with the mark wait for a ruling. The text adds the evidence of compile time for a merge
inside a set taken whole, the two forms of an inline module, the rule for shaders, and the
section "The rulings of the audit". The pair `replication` and `replication_codec`, the placer
crates and the four crates above 15 go to the audit and not to an issue each. The old text of
"The crates that exist" was:

> Proposed. No mass merge follows this RFD. A crate is evaluated again when a change touches it
> for another reason, or when an issue proposes a merge. Each merge is one issue and one pull
> request, with the reasons and the evidence of this RFD.

The maintainer also added `wtransport` to the row "Bot" of the table "The profiles", with the
approval of the four new network crates of RFD 53.

2026-12-13: a note of RFD 53 (`docs/rfd/0053-network-crates.md`). The redesign of
`mcrs_minecraft_network` of section "The crates above 15 today" is RFD 53. The crate now holds
10 entries in `src/`. RFD 53 also corrects a number of section "What is known": ten modules of
`mcrs_minecraft_network` were behind a feature, not four.

2026-12-13: a note for section "The crates that exist". The redesign of `mcrs_minecraft_protocol`
closes the finding of #1263 for that crate. The crate has 15 entries in `src/`, no subdirectory
and no inline direction module. Its capability is the wire protocol without game data, as a proxy
uses it. A row of the profile "Proxy" checks that its tree holds no Bevy, no `tokio`, no
`registries` and no crate of the play packets. A second row checks the same for the example
`mcrs_minecraft_status_ping`, without the `tokio` rule.

2026-12-23: a note for section "The checks". The `portability` trigger of `xtask`, its profile
check and the file `crates/profiles.json` are removed. The notes above that name a profile row
record the state of their date.

2026-12-29: `xtask` is removed. **Superseded**: each sentence above that names a check of `xtask`.
CI runs korsai with its baseline, and the test of `tools/mcrs_crate_layers` checks the layers.
