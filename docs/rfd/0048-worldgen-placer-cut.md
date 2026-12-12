# RFD 48: The placers and the structure families, the verdict for step 6 of RFD 26

- Authors: andreypfau
- State: published
- Labels: crate, worldgen

This RFD answers open question 2 of RFD 43 and open question 2 of RFD 47. It covers the last
three worldgen lines of `.deslop-please.allow`:

- `crates/rules/worldgen/mcrs_minecraft_worldgen_feature_place/src/`,
- `crates/rules/worldgen/mcrs_minecraft_worldgen_structure_place/src/`,
- `crates/data/worldgen/mcrs_minecraft_worldgen_structure/src/hardcoded/`.

The result has four parts.

- The candidate of RFD 47 fails. The profile "Minigame server" refuses the growth group too, and
  the remainder of the placers keeps 31 entries with no witness for a pair inside it.
- No other test of RFD 14 or RFD 26 gives a cut that the author proposes. No profile finds a
  refused cost in the three sets. No specification takes a strict subset of a set. The placement
  pass closes no set. The dense type-id dispatch gives no witness. One pair of families passes
  determination 14 of RFD 14 by its letter, but its witness rests on two helper functions that
  belong to the lower model. Question 2 gives it to the maintainer.
- The cause is in RFD 2, which is fixed: a developer takes the vanilla world generator whole, and
  a data pack selects each member of a set by its type id. Thus no user exists inside a set, and
  the witness test of RFD 14 has no subject there.
- No design that the author proposes inside the binding rules of the coordinator removes the
  three lines. This RFD gives the measurements, the questions that the maintainer must answer,
  and the steps for each answer.

The coordinator made the determination for the maintainer, who delegated the design decisions.
Section "Determination" records it. Names in this RFD drop the prefix `mcrs_minecraft_`.

## Problem

RFD 43 and RFD 47 measured that the plugin cut and feature growth give no witness inside these
sets. A data pack can name each of the 60 type ids of the feature codec, so each user of the
dispatch names each placer. RFD 47 lists one candidate that nobody measured: a group dispatch,
with the profile "Minigame server" as the witness. The coordinator gave this order: measure that
candidate first; when it fails, design by step 6 of RFD 26.

The coordinator also gave binding rules. A design that breaks one is wrong, and the design
changes, not the rule. The rules forbid an `#[allow]` or an `#[expect]`, a feature that hides
code, a change of the lint rule, a lint blind spot, a unit struct as a name space, a crate for
one helper, a submodule directory as a workaround, a merge of files only to lower a count, a
re-export shim, an invented witness, and an API that is wider only for a test. Each crate has at
most 15 entries by `ls src | wc -l`. Each new crate has a witness by the command of RFD 14 or
RFD 26, measured now.

## What is known

The author read the facts from commit `1777f0994` to commit `9c2614f7f`. The stand-alone trees
ran at `64b8ff0e8`. The author counted the entries again at `1404f9e8f`. No commit from
`1777f0994` to `1404f9e8f` touches `crates/rules/worldgen`, `crates/data/worldgen` or
`crates/data/feature` (`git log -- <directories>`). Each `cargo tree` command ran with
`CARGO_BUILD_RUSTC_WRAPPER=` in the environment. `grep -c '^wide-directory'
.deslop-please.allow` gives 21.

### The three sets

| Set | Entries | Lines | Users (`cargo tree -i <crate> -e normal --workspace --depth 1`) |
|---|---|---|---|
| `worldgen_feature_place/src/` | 39, with `tree/` (8 files) and `lib` | 11520 | `worldgen_generator` |
| `worldgen_structure_place/src/` | 16 | 6241 | `worldgen_generator` |
| `worldgen_structure/src/hardcoded/` | 16: 15 families and `mod.rs` | 4834 | the crate itself; the crate has 13 entries in `src/` and the users `vanilla_worldgen`, `worldgen`, `worldgen_builtin`, `worldgen_generator`, `worldgen_structure_place`, `worldgen_template_place`, and the tool crate `worldgen_generator_fixtures` |

`tree/` and `hardcoded/` are submodule directories. `AGENTS.md` asks for the files of a crate
flat in `src/`.

### The stand-alone trees

The command is the stand-alone tree of RFD 26, section "The checks". The columns count the
crates of each cost of the profile table.

| Root | Crates | `bevy*` | `tokio` | `network` | `wgpu` | engine | `vanilla_*` | worldgen crates |
|---|---|---|---|---|---|---|---|---|
| `worldgen_feature_place` | 126 | 0 | 0 | 0 | 0 | 0 | 0 | `density`, `density_function`, `density_router`, `feature`, `key`, `structure`, `surface`, `template_place` |
| `worldgen_structure_place` | 126 | 0 | 0 | 0 | 0 | 0 | 0 | the same, with `structure_place` and without `feature_place` |
| `worldgen_structure` | 123 | 0 | 0 | 0 | 0 | 0 | 0 | `density`, `density_function`, `density_router`, `feature`, `key`, `surface` |
| `worldgen_template_place` | 125 | 0 | 0 | 0 | 0 | 0 | 0 | the tree of `worldgen_structure` |

### The dispatch of the placers

`Generator` of `generator.rs` in `worldgen_generator` has 57 arms. Each arm holds the compiled
form of one or more type ids. The table below gives the production files of the generator that
name a module of `worldgen_feature_place`, from a scan of the paths without the test modules.

| File of `worldgen_generator` | Placer modules that it names | Destination (RFD 43, RFD 47) |
|---|---|---|
| `generator.rs` | 35 | `worldgen_feature_run` |
| `feature_compile.rs` | 32 | `worldgen_feature_run` |
| `resolver.rs` | 4: `mossy_carpet`, `multiface_growth`, `tables`, `tree` | `worldgen_feature_run` |
| `trees.rs` | 1: `tree` | `worldgen_feature_run` |
| `beta_ores.rs` | 1: `ore_beta` | `worldgen_feature_run` |
| `feature_program.rs` | 1: `tree` | `worldgen_decoration`, which depends on `worldgen_feature_run` |

Each file with a strict subset is a part of the dispatch chain, and the destination crate of
each holds the full dispatch. No crate outside `worldgen_generator` names a placer module.

### The edges inside the placers

The production code of 17 placer files names `crate::tree`. 15 of them name
`tree::provider::StateProvider`, the compiled block state provider. `fallen_tree`,
`multiface_growth`, `patch` and `sculk_patch` name items of `tree::trunk` or `tree::decorator`.
The test modules of 34 files name `tree::provider::fake::FakeVolume`, a test volume in `src/`.
`huge_mushroom`, `patch`, `simple_block` and `terrain_skin` name `tables`, and `tables` names
`mossy_carpet`. `lib.rs` holds two functions: `random_direction` and `face_bit`.

Each file holds one or more `place_*` functions with their compiled types. `end.rs` holds six
`place_*` functions, `terrain_skin.rs` four, `blob.rs` three. The author read the entry points
of each placer file and the bodies of four families. The author did not compare the bodies of
the placers.

`worldgen_feature_place` has the features `fast` and `test-support`. `fast` forwards to
`worldgen_feature/fast` and gates no module. `test-support` gates two items in
`tree/decorator.rs` and adds no dependency. `worldgen_structure_place` and `worldgen_structure`
have no feature.

### The growth closure

GRO-SRC-001 of `docs/spec/feature-growth.md` lists the feature types that the growth sources
reach in the vanilla data pack: `tree`, `huge_brown_mushroom`, `huge_red_mushroom`, `huge_fungus`,
`vegetation_patch`, `simple_block`, `overlay`, `weighted_random_selector`, `block_column` and
`no_op`. The arms of `Generator` give the files.

| Type | File |
|---|---|
| `tree` | `tree/` |
| `huge_brown_mushroom`, `huge_red_mushroom` | `huge_mushroom` (names `tables`) |
| `huge_fungus` | `huge_fungus` |
| `vegetation_patch` | `patch` (names `tables`) |
| `simple_block` | `simple_block` (names `mossy_carpet`, `tables`) |
| `block_column` | `block_column` |
| `overlay`, `weighted_random_selector`, `no_op` | no placer file; the dispatch holds them |

The closure is 8 entries and `lib`. The remainder is 30 files and `lib`. The remainder names
`StateProvider` and `tables`, so the growth group is the lower part of the pair.

### The families

Each family file holds two public functions, `site` and `layout`. Seven family files also hold
the constant `TEMPLATES`: `end_city`, `igloo`, `nether_fossil`, `ocean_ruin`, `ruined_portal`,
`shipwreck` and `woodland_mansion`.

| Item | The files of `worldgen_structure` that name it |
|---|---|
| `site` and `layout` of each family | `plan.rs` only, in one `match` on `StructureKind` |
| `TEMPLATES` of the seven families | `lib.rs` only, in one `match` on `Structure` |
| `hardcoded::ocean_monument::rebuild` | `piece_nbt.rs` |
| `PieceWeight`, `WeightTable` (in `mod.rs`) | `fortress`, `stronghold` |
| `TableEntry` (in `mod.rs`) | `stronghold` |
| `on_top_of_chunk_centre` (in `mod.rs`) | 6 families |
| `single_piece_site`, `lowest_corner_site` (in `mod.rs`) | 2 families each |
| `corner_heights`, `lowest_y` (in `mod.rs`) | `shipwreck` |

Each function of `mod.rs` takes `&mut Context<'_, impl SiteWorld>` as its first parameter.
`Context` is a type of `site.rs`.

Outside the crate, three files name an item of a family.

| Item | Its body | Other readers |
|---|---|---|
| `mineshaft::decorates_first(ColumnPos, ColumnPos) -> Ordering` | orders two columns by the distance of their centres from the origin, then by `x` and `z` | `mineshaft.rs` of `worldgen_structure_place`, `structures/place.rs` of the generator |
| `ruined_portal::heightmap(PortalPlacement) -> HeightmapName` | maps a placement of `structure_piece` to a heightmap | `portal.rs` of `worldgen_structure_place` |
| `TEMPLATES`, `PORTALS`, `GIANT_PORTALS`, `BEACHED`, `OCEAN` of three families | the template ids | `structures/mod.rs` of the generator |

The modules of `worldgen_structure` that each user names, from a scan of the production paths:

| User | Modules and items |
|---|---|
| `worldgen_template_place` | `spawn_condition` |
| `worldgen` | `TerrainAdaptation` |
| `worldgen_builtin` | `Structure`, `StructureSet` |
| `vanilla_worldgen` | `frozen`, `piece_nbt` |
| `worldgen_structure_place` | `hardcoded`, `orient`, `piece`, `PieceBox`, `spawn_condition`, `frozen`, and four types of `lib.rs` |
| `worldgen_generator` | 17 modules and items, `hardcoded` and `plan` included |

### The structure placers

| Module | Files of the crate that name it | Other crates that name it |
|---|---|---|
| `canvas` | 8 family painters | `structures/place.rs` of the generator |
| `template_piece` | `end_city` | `feature_program.rs`, `structures/place.rs` |
| `scattered` | `after_place` | `feature_program.rs`, `structures/place.rs` |
| `after_place`, `template`, `portal` | none | `structures/place.rs`; `template` and `portal` also `feature_program.rs` |

`template_piece.rs` holds the painters of two families, igloo and shipwreck, and two functions
that `end_city.rs` and the generator call. No file holds one type that exactly one other file
names.

### A user that selects a type in code

A search of `docs/spec/` for the ids `end_spike`, `end_podium`, `end_gateway`, `bonus_chest`,
`end_platform`, `void_start_platform` and `monster_room` finds no rule that places a feature
outside world generation. The hits are block names in tables of other subjects. No
specification states a block behaviour that shares a placer with a feature type. The vanilla data
pack is not in the repository, so this RFD does not measure a grouping by the decoration step of
a placed feature.

### The placers, measured again

The author measured `worldgen_feature_place` again at `a53270380`. Each number below comes from a
command that anyone can run.

- **One production user.** `cargo tree -i mcrs_minecraft_worldgen_feature_place -e normal
  --workspace --depth 1` names `worldgen_generator` and no other crate. A search of `tools/` and
  `examples/` finds no Rust user. Only `tools/fixtures.json` names its `tests/` directory.
- **Counts.** `ls src | wc -l` gives 39. The 38 files and the 8 files of `tree/` give 46 entries
  when `tree/` is flat. `wc -l` gives 17265 lines in `src/`, and 10 files hold more than 500
  lines.
- **Grouping by data.** The type ids of the data pack select the placers. 8 files form the growth
  closure of GRO-SRC-001. 17 files, with the closure inside them, name `crate::tree` outside
  their test module. The other 20 files, without `lib`, do not name it. Each group follows the
  type ids and no user of code.
- **Long files.** `trunk.rs`, `decorator.rs`, `speleothem.rs`, `foliage.rs` and `provider.rs`
  hold from 808 to 1480 lines. A file that takes the items of another file passes the limit of
  about 500 lines, so the files have no capacity for a merge.
- **No user in code.** `docs/spec/` names no module of the crate and no user that calls a placer
  by code. The section "A user that selects a type in code" lists the search.
- **Dead and duplicate items.** `Replacement` of `replace_single_block.rs` has the fields of
  `OreReplacement`. `place_scattered_ore` is a function over `CompiledOre`, and it sits in a file
  of its own. `tree/size.rs` holds 86 lines that only `tree/mod.rs` reads. `connection_index`,
  `iron_bars_index` and `face_index` are `pub`, and no crate outside reads them. These items need
  no new crate. A step of the placer cleanup removes them.

### Other checks

- **Open pull requests.** #707, #1145, #1158, #1205 and #1217 are open. No one of them touches a
  crate of this RFD (`gh pr list --state open --json files`).
- **Generator.** `owners.rs` of `keys_generator` names no crate of this RFD. It names
  `worldgen_feature`, whose 16 generated key files the lint does not count.
- **Site.** `crates/overview.mdx` (two languages) lists the manifests of the three crates in its
  `sources`, and has one row for each crate.
- **Directories.** `crates/rules/worldgen` has 6 crates. RFD 43 and RFD 47 bring it to 11.
  `crates/data/worldgen` has 12.

### The spike of answer (a)

A spike measured answer (a) of question 1 at `292a74f7d`. It was a reading spike, not the run of a
fixed seed. It read the full production bodies of 24 placer files and of `Generator::place`. It
read only the signatures of `room`, `crevasse`, `geode`, `fallen_tree`, `root_system` and `tree/`.
It read only the first part of `iceberg`, `speleothem`, `sculk_patch`, `huge_mushroom` and
`huge_fungus`, and it only searched `feature_compile.rs`. These files hold at most 11 entries, and
the gap to the count is 22. Thus the result does not depend on them.

A kernel is real only when its members make one ordered trace of random draws, reads and writes,
and differ only by values.

| Proposed kernel | Result | Evidence |
|---|---|---|
| The ore target: `ore`, `scattered_ore`, `replace_single_block` | Real | The three files hold the same loop over the targets. With a discard chance of 0, the test of air exposure returns before a draw, so the traces are equal. |
| The column walk: `block_column`, `single_block_pillar`, `block_pile`, `stepped_column`, `fill_layer`, `bamboo` | A forced union | The traces differ: all heights and then a cut; one float for each step and a nested feature; a disc of two layers with 2 or 3 floats for each cell; three integers for each column and then a scan; no draw. |
| The shape fill: `blob`, `spike`, `iceberg`, `lake`, the end island | A forced union | They share only a radius test. Each test has its own rounding, and each placer draws at a different point. |
| The beta ores and the modern ores | A forced union | The beta form uses another volume, another random source and a fill for each step. The modern form adds a heightmap test, a sphere list and bounds for each column. |
| The three speleothems | Shared already | `speleothem_single` calls `Growth` of `speleothem`. A merged file holds 1232 lines and three primary items. |
| The spread: `neighbor_spread`, `patch`, `multiface_growth`, `sculk_patch`, `projected_patchy_square` | A forced union | Each spreads in a different order: a count of neighbours, a rectangle with an edge chance, a shuffle of directions, a state machine of cursors. |
| `end.rs`, `terrain_skin.rs` | Themes | The two files hold ten unrelated bodies. |

The unit tests pin the number of draws of each placer. Five placers take a nested feature, so the
recursion stays in the dispatch.

The result: 49 placers give 48 distinct traces, and the limit is 14 kernels. Thus answer (a)
fails. One unification is real: `replace_single_block` becomes a case of the ore with a discard
chance of 0. It lowers the count from 38 to 37, or from 44 to 43 when `tree/` is flat. The golden
tests of the generator measure this unification with fixed seeds. The spike refuses three other
moves:

- `ore_beta` into `beta_ores.rs` of the generator. The move goes up a crate, and RFD 26 allows
  only a move down.
- `mossy_carpet.rs` into `tables.rs`. The placement pass counts `resolver.rs` of the generator as
  a second reader.
- `tables.rs` and `mossy_carpet.rs` into `worldgen_feature`. The files have no second user, and
  the move only moves the count.

### The decoration steps of the feature types

The update tool unpacks the data pack of the pinned client jar into the cache directory
(`mcrs_minecraft_client_jar::vanilla_data`). A script read the field `features` of each biome of
that data pack at `56fa5da96`, and of the pack `assets/mcrs/datapacks/beta`. The index of a list
in `features` is the decoration step. The script followed each placed feature to its configured
feature. It also followed each nested feature: the field `feature` of a placed feature and of a
selector entry, the field `default`, and the field `data` of `weighted_random_selector`. The type
list is `minecraft:worldgen/feature_type` of `assets/mcrs/reports/registries.json`. A reference is
one pair of a biome and a type that its features reach in one step.

GEN-STG-009 of `docs/spec/generation-stages.md` puts the eleven decoration steps into four phases.
Phase 1 holds the steps from `raw_generation` to `strongholds`, phase 2 holds
`underground_ores`, `underground_decoration` and `fluid_springs`, phase 3 holds
`vegetal_decoration`, and phase 4 holds `top_layer_modification`. Seven types have references in
more than one step, so the phase is the key, not the step.

| File | References by phase | Phase |
|---|---|---|
| `blob` | `block_blob` 2 and `delta_feature` 1 in phase 1; `netherrack_replace_blobs` 2 in phase 2 | 1 |
| `end` | `end_island`, `end_gateway`, `end_spike` 1 each in phase 1; `end_platform`, `void_start_platform` 1 each in phase 4; `end_podium` none | 1 |
| `geode`, `iceberg`, `lake`, `projected_patchy_square`, `single_block_pillar`, `spike`, `stepped_column` | 57, 4, 113, 1, 5, 1 and 8, all in phase 1 | 1 |
| `ore_beta` | `mcrs:beta_populate` 11 in phase 1, from the beta pack | 1 |
| `room` | `monster_room` 114 in phase 1; `bonus_chest` none | 1 |
| `root_system` | 1 in phase 1, 1 in phase 3 | none |
| `block_pile`, `fill_layer` | none | none |
| `ore_modern` | `ore` 1486 and `scattered_ore` 10 in phase 2; `replace_single_block` none | 2 |
| `crevasse` | 1 in phase 2 | 2 |
| `neighbor_spread` | 10 in phase 2, 3 in phase 3 | 2 |
| `speleothem` | `speleothem_cluster` 3 in phase 2; `large_speleothem` 2 in phase 1 | 2 |
| `speleothem_single` | `speleothem` 4 in phase 2 | 2 |
| `spring` | 126 in phase 2, 4 in phase 3 | 2 |
| `terrain_skin` | `disk` 168 and `underwater_magma` 56 in phase 2; `disk` 1 and `blue_ice` 2 in phase 1; `freeze_top_layer` 57 in phase 4 | 2 |
| `sculk_patch` | 1 in phase 2 | 2 |
| `bamboo`, `block_column`, `chorus_plant`, `coral`, `fallen_tree`, `huge_fungus`, `huge_mushroom`, `patch`, `vines` | 2, 69, 3, 10, 31, 4, 4, 5 and 4, all in phase 3 | 3 |
| `multiface_growth` | 56 in phase 3, 1 in phase 2 | 3 |
| `simple_block` | 420 in phase 3; 17 in phase 2; 13 in phase 1 | 3 |

No file has phase 4. `sculk_patch` names `multiface_growth`, and `speleothem_single` names
`speleothem`, so rule 2 of determination 3 decides their parts. `block_pile` is reached only through the template pools of the villages, not
through a biome.

## Determination

The coordinator decided these points for the maintainer, who delegated the design decisions.

1. **Question 1: answer (b).** The spike of answer (a) failed (section "The spike of answer (a)").
   RFD 14 gets determination 26, with the text of step 1 of section "Migration". The witness test
   yields for a set that one static registry selects. The count of 15 stays, and the cut follows
   the one-way `crate::` edges.
2. **Question 2: no.** The two families are not cut as a pair. A correct placement of
   `decorates_first` and `heightmap` removes the witness, so the cut is a split by count.
3. **Question 3: the edges first, and then the phase.** Step 5 of section "Migration" puts each
   placer file into a part by these rules, in this order:
   1. An item that members of two or more parts name goes to the lower part.
   2. A file that names an item of another placer file goes to the part of that file.
   3. Each other file goes to the phase of section "The decoration steps of the feature types"
      that holds more than half of its references.
   4. A file with no such phase stays in `worldgen_feature_place`.

## Proposal

### The verdict on the candidate of RFD 47

The candidate is a generic set of placer groups. A minigame server that grows plants takes only
the growth group of section "The growth closure". The candidate fails for three reasons.

1. **The remainder has no witness.** The growth group is 8 entries. The remainder is 30 files
   and `lib`: 31 entries. A cut of the remainder needs a witness for each pair of its parts
   (determination 15 of RFD 14). The dispatch is the one user of the remainder, and it names
   each module (section "The dispatch of the placers").
2. **The profile refuses the part.** The row "Minigame server" of RFD 26 refuses "the features
   of world generation". The rows of `crates/profiles.json` refuse `mcrs_minecraft_worldgen*`,
   except `worldgen_key`. A crate of the growth group holds `worldgen_feature` in its tree, as
   each placer does. Thus the row refuses the part and the remainder equally, and condition 3 of
   step 4 is false. A ruling that the growth group is not a feature of world generation changes
   the profile to fit the cut. RFD 26 refuses a user that the author invents.
3. **A lean build breaks GRO-PLC-001.** A data pack that gives `minecraft:oak` a type outside the
   group gives a load error. The specification places what the registry holds.

### The verdict on each other design

| Design | Test | Result |
|---|---|---|
| A part that a feature gates | step 2 of RFD 26 | Fails. No feature of the three crates gates a dependency (section "The edges inside the placers"). |
| A part that moves down a layer | step 3 of RFD 26, condition 1 | Fails. The three stand-alone trees hold no Bevy and no `tokio`, so no file uses a dependency of its layer that a lower layer refuses. |
| The pair {`mineshaft`, `ruined_portal`} and the other 13 families, with `worldgen_structure_place` as the witness | determination 14 of RFD 14 | Passes by the letter. The author does not propose it. See section "The pair of two families". |
| A group of placers or of families for the profile "Model and structure viewer", "Online world map", "Bot" or "Kernel caller" | step 4 of RFD 26, condition 3 | Fails. No stand-alone tree of the three sets holds a cost that these profiles refuse (section "The stand-alone trees"). The remainder holds no refused cost that the part does not hold. |
| A group for the profile "Minigame server" | the same | Fails. The row refuses each worldgen crate equally. |
| A group with a dependency of its own | determinations 8 and 16 of RFD 14 | Fails. `room.rs` alone names `worldgen_template_place`, `loot` and `entity_type_key`. No production crate takes the other placers without `room.rs`. |
| A user that names a strict subset | determination 13 | Fails. Each strict-subset reader is a file of the dispatch chain (section "The dispatch of the placers"). No specification places a feature by code. |
| The placement pass | step 1 of RFD 26; determinations 9, 17, 20 to 22 of RFD 14 | Closes no set. See section "The placement pass". |
| The families above the structure model | determination 13 | A witness exists, but the new crate has 16 entries or more. See section "The families above the model". |
| The dense type-id dispatch | `AGENTS.md`, "Ownership, locks, dispatch and allocation" | No witness, and no compiled form without a closed sum. See section "The dense type-id dispatch". |
| The members as data over a few kernels (the path of RFD 30) | RFD 30 | Fails. 49 placers give 48 distinct traces, and the limit is 14 kernels. See section "The spike of answer (a)". |

### The placement pass

- **`hardcoded/`.** `plan.rs` is the one caller of each `site` and `layout`. RFD 27 reads a
  `pub` function as the primary item of its file (determination 22 of RFD 14), and RFD 38
  applies that reading to the families. Thus no family moves into `plan.rs`. The functions of
  `mod.rs` take `Context`, so Reading C puts them in `site.rs` as methods. `mod.rs` then holds
  the weight table, which two families name, and `AGENTS.md` lets a module with submodules hold
  only `mod` lines. The table needs its own file, and `hardcoded/` has 16 or 17 entries.
- **`worldgen_structure_place`.** No file holds one type that exactly one other file names. The
  count stays 16.
- **`worldgen_feature_place`.** No placer file has exactly one namer in the crate; the dispatch
  in another crate names each. `FakeVolume` is a `#[cfg(test)]` module inside `tree/provider.rs`,
  and the unit tests of 34 files in `src/` read it. A `tests/` directory cannot serve those tests.
  `FakeVolume` goes to `worldgen_fixtures`, or `BoxRegion` of `worldgen_feature` replaces it.
  Either way the count stays 39. `face_bit` and `random_direction` leave
  `lib.rs`, and each needs a place that this RFD does not fix.

### The families above the model

`worldgen_template_place` names only `spawn_condition` of `worldgen_structure`. `worldgen` names
only `TerrainAdaptation`, and `worldgen_builtin` names only `Structure` and `StructureSet`. Thus
three production crates take the structure model without the families, and a crate of the
families above the model has a witness by determination 13.

The new crate holds the 15 families, `lib`, and the dispatch of `plan.rs`. The weight table can
go down into `worldgen_structure` as a part of the piece model, and the `TEMPLATES` constants can
go down beside `Structure`. Then the crate has 17 entries. If a table of the user holds the
dispatch, it has 16. The line moves and does not go. A cut of the families into two crates needs
a witness for the pair, and no user takes one family without the others.

### The pair of two families

`worldgen_structure_place` names `decorates_first` of `mineshaft` and `heightmap` of
`ruined_portal`, and no item of the 13 other families. Thus a cut of the families into
{`mineshaft`, `ruined_portal`} and the other 13 has a production witness today: that crate
builds with the first part and without the second (determination 14). The counts are estimates:
the first part has 3 entries, and the second has 14 when `plan.rs` goes to its caller, the
functions of `mod.rs` go to `site.rs`, and the weight table goes down to the piece model.

The author does not propose this cut, for two reasons.

- The witness rests on two helpers that belong to the lower model. `decorates_first` orders two
  `ColumnPos` values and names no mineshaft item. `heightmap` maps a value of `PortalPlacement`,
  a type of `structure_piece`. RFD 26 lets a type and its property move down to the crate that
  owns the concept. That move removes the witness, and the two crates then have no meaning.
- The part is the set of families that a painter needs a helper from. No rule and no user
  selects it, so the cut lowers the count and spares no build.

Question 2 asks the maintainer.

### The dense type-id dispatch

This section is an analysis, not a measurement. RFD 43 proposes a table on the dense id of
`feature_type` and `structure_type`, with `fn` pointers for each type. The compiled value of a
type then needs one type for each table entry. `AGENTS.md` forbids `dyn` and `Any`. Without
them, the value is a closed sum, or the set is a type parameter.

- A closed sum of the compiled values names each placer. The crate that holds it is the one user
  of each placer, as `Generator` is today.
- A type parameter, for example a set that the server names, puts the sum in the crate that
  names the set. Each program that runs the vanilla data pack names the full set.

Thus the table moves the closed dispatch to another crate. It gives no user that takes a part.

### The cause

RFD 2 says: "A developer uses the vanilla world generator or writes another one, and nobody
reaches inside it." The data pack selects each placer and each family by its type id, and
GRO-PLC-001 asks the same of growth. Thus each production user takes each member, by the
principle and not by an accident of the code. The witness test of RFD 14 looks for a user inside
a set, and RFD 2 says that no such user exists.

Determination 3 of RFD 14 says that a crate with no cut has a defective design. Here the shape of
the code is the form that `AGENTS.md` allows: "A heterogeneous set is a generic parameter or an
enum." The members are distinct algorithms, and a member of 61 lines (`vines.rs`) is one
function. Thus the conflict is between the count and the witness test for a set that a user takes
whole. No code change removes it. Question 1 asks the maintainer which rule yields.

### The verdict for each line

| Line | Verdict | Step that removes it |
|---|---|---|
| `worldgen_feature_place/src/` | no cut inside the binding rules | the step of the answer to question 1 |
| `worldgen_structure_place/src/` | no cut inside the binding rules | the step of the answer to question 1 |
| `worldgen_structure/src/hardcoded/` | no cut that the author proposes; the families crate above the model has a witness and 16 entries or more; the pair of section "The pair of two families" passes by the letter | the step of the answer to question 2, or of question 1 |

### The changes to other RFDs

- - **RFD 43, question 2.** This RFD gives the measured answer: no cut that the author proposes
  exists inside the binding rules. The candidate change of section "The sets that this design
  does not cut" gives no witness, and its compiled form needs a closed sum.
- **RFD 47, question 2.** Direction (a) fails (section "The verdict on the candidate of RFD 47").
  Direction (b) is this RFD.
- **RFD 26, determination 5 and the row of `worldgen_structure_place`.** The crate waits for
  question 1 of this RFD, not for the cut of `worldgen_generator`.
- **RFD 14.** Answer (b) of question 1 adds a determination. Section "Migration" gives its text.
- **RFD 38, section "Options not chosen".** RFD 38 refuses a cut of the placers by kind, because
  it is a split by topic. Answer (b) of question 1 reverses that refusal for a set that a user
  takes whole.

## Migration

No step runs before the maintainer answers question 1. Each step is one pull request and one
implementer job. A step that adds a crate updates `docs/crates.md` and the `sources` of
`crates/overview.mdx` in two languages, and leaves no re-export of a moved item.

**With answer (a), a new model of the members:** one research job, a spike as in RFD 30. It tries
to write five placers of different shapes as data over shared kernels, and it measures the
result of a fixed seed against the code of today. No step removes a line before the spike shows
a model with fewer than 15 kernels.

**With answer (b), the recommended answer:**

1. **The determination.** Type `docs`. RFD 14 gets this determination: "A set whose members one
   static registry selects, and that RFD 2 calls taken whole, needs no witness for a cut inside
   it. The edges between the parts go one way. No part is a crate for one helper
   (determination 24). Each part has at most 15 entries. The lower part holds the items that
   members of two or more parts name." The
   row of `worldgen_structure_place` in RFD 26 names this RFD. No code. About 40 lines.
2. **The placement.** Type `refactor`. Crates: `worldgen_structure`. The functions of
   `hardcoded/mod.rs` become methods of `Context` in `site.rs`. The weight table goes to
   `piece_weight.rs`. The `TEMPLATES` constants go to the file of `Structure`. `FakeVolume` of
   `worldgen_feature_place` goes to the fixtures crate `worldgen_fixtures`, or `BoxRegion` of
   `worldgen_feature` replaces it. The unit tests in `src/` read it, so a `tests/` directory does
   not serve them. Entries: `worldgen_structure/src` 13
   to 14; `hardcoded/` 16 to 16. Tests: none new. About 300 changed lines.
3. **The families.** Type `refactor`. Crates: `worldgen_structure_family` and
   `worldgen_template_family` (new, layer 4, in `crates/data/worldgen`, which then has 14
   crates), `worldgen_structure`, `worldgen_generator`, `worldgen_structure_place`. The families
   split by a key that the code shows: the seven families with `TEMPLATES` read templates of the
   data pack and go to `worldgen_template_family`; the eight others go to
   `worldgen_structure_family`. The entries are estimates: about 9 and 10.
   `plan.rs` names each family, so it goes to its caller, the structure planner of RFD 43.
   `piece_nbt.rs` calls `ocean_monument::rebuild`, so it goes above the procedural families or
   the call moves to the planner; the step measures which. Witness of the model below the
   families: the stand-alone tree of `worldgen_template_place` holds no family crate. This step
   removes the line of `hardcoded/`.
4. **The structure placers.** Type `refactor`. Crates: `worldgen_structure_place`, which keeps
   the painters of the eight families and `canvas`, and `worldgen_template_family_place` (new,
   layer 4, in `crates/rules/worldgen`), which takes `template`, `template_piece`, `portal`,
   `end_city`, `nether_fossil` and `woodland_mansion`. The entries are estimates: about 10 and 8.
   `after_place.rs` names `scattered` and `woodland_mansion`, so the step measures its side. This
   step removes the line of `worldgen_structure_place/src/`.
5. **The placers.** Type `refactor`. Crates: `worldgen_feature_place` and two or three new
   crates. The lower part is `tree/` as its own crate, `worldgen_tree_place` (new), with
   `StateProvider`, `tables` and `random_direction`; it ends the submodule directory. The other parts follow the rule of step 1 and determination 3:
   `worldgen_underground_place` (new) takes the files of phase 2, `worldgen_vegetation_place`
   (new) takes the files of phase 3, and `worldgen_feature_place` keeps the files of phase 1 and
   the files with no phase. The new crates are in layer 4, in `crates/rules/worldgen`. This step
   removes the line of `worldgen_feature_place/src/`.

**With answer (c), one crate for each member:** about 38 placer crates, 15 family crates and 15
structure placer crates, in new sub-group directories. Each small member breaks determination 24
of RFD 14. The author does not give the steps.

The checks of each step: `cargo nextest run -p <crate>` for each crate that the step touches,
and `cargo nextest run --workspace` once before the push; `cargo run -p xtask -- commit`;
`ls <crate>/src | wc -l` for each crate of the step; `grep -c '^wide-directory'
.deslop-please.allow` does not go up; `cargo run -p xtask -- profiles`.

Stop rules. The implementer stops and reports to the author when one of these occurs.

- A crate of a step gets a 16th entry.
- A part of a step has a `crate::` edge into another part of the same step in both directions.
- A step needs a new `#[allow]`, a new `#[expect]`, a feature that hides a module, or a
  re-export of a moved item.
- The stand-alone tree of `worldgen_template_place` holds a family crate after step 3.

## Options not chosen

| Option | Why not |
|---|---|
| The group dispatch with the profile "Minigame server" | Section "The verdict on the candidate of RFD 47". |
| A new profile row for a server that runs only some feature types | RFD 26 refuses a user that the author invents. RFD 2 says that nobody reaches inside the generator. |
| A plugin crate for each placer group, as the witness of the group | The plugin exists only to be the witness. RFD 43 refused it. |
| Merge the small placer files or families | The coordinator forbids a merge only to lower a count. |
| Keep `hardcoded/` and `tree/` as submodule directories | `AGENTS.md` asks for flat files, and the coordinator forbids a submodule directory as a workaround. |
| The families as jigsaw data | The families are distinct algorithms. A jigsaw form gives another random sequence, so a seed gives another world. |

## Open questions

Section "Determination" answers the three questions.

1. **For the maintainer: which rule yields for a set that a user takes whole?** The three sets
   have no witness inside them, and RFD 2 says that none can exist. Three answers exist.
   - (a) No rule yields. The members get a new model as data over a few kernels, and a spike
     measures it first. No line goes before the spike succeeds. The author expects a failure,
     because each member is a distinct algorithm.
   - (b) The witness test yields for this kind of set, by a new determination of RFD 14. The
     count of 15 stays, and the cut follows the `crate::` edges, as step 1 of "Migration" states.
     The crates of such a cut have no witness, so the coordinator rule "each new crate has a
     witness" also yields for them.
   - (c) Determination 24 of RFD 14 yields. Each member becomes a crate.

   Recommended answer: (b). It keeps the count and RFD 2. It is limited to a set that one static
   registry selects, which a command can check. It needs the maintainer, because determination 3
   of RFD 14 says that no exception exists, and the coordinator forbids an invented witness.
2. **For the maintainer: the pair of two families.** Is the cut of section "The pair of two
   families" valid? It passes determination 14 today, and it removes the line of `hardcoded/`
   with two crates of about 3 and 14 entries. Its witness goes away when `decorates_first` and
   `heightmap` move down to the concepts that own them. Recommended answer: no. A cut whose
   witness a correct placement removes is a split by count.
3. **For the maintainer, with answer (b): the grouping of the 30 other placers.** The code gives
   one lower part, `tree/` with `StateProvider` and `tables`. It gives no key for the rest.
   Recommended answer: measure the decoration step of each feature type in the vanilla biomes
   with the update tool first, and use it when each type has one step.

## What would reopen this

- A production crate or a specification that places one feature type or one family by code, for
  example the dragon fight, the bonus chest or the `place` command. Then that user is a witness.
- A change of RFD 2 that lets a developer take a part of the vanilla generator.

## Objections

The review pass of RFD 1 did not run. No objection is recorded.

## References

- RFD 2: The mission, principles and values. `docs/rfd/0002-mission-principles-values.md`.
- RFD 14: The crate rule and the sub-group directories of a layer.
  `docs/rfd/0014-crate-rule-and-layer-groups.md`.
- RFD 26: The cut criteria for a crate that has no witness. `docs/rfd/0026-crate-cut-criteria.md`.
- RFD 30: Item components as shapes. `docs/rfd/0030-item-component-shapes.md`.
- RFD 38: Cut the world generation crates. `docs/rfd/0038-worldgen-cut.md`.
- RFD 43: Cut the world generation plugin into generator plugins.
  `docs/rfd/0043-worldgen-generator-plugins.md`.
- RFD 47: Feature growth. `docs/rfd/0047-feature-growth.md`.
- `docs/spec/feature-growth.md`, `crates/profiles.json`, `AGENTS.md`.

## Status

2026-12-10: first text. The author measured the facts from `1777f0994` to `9c2614f7f` and
counted again at `1404f9e8f`. The candidate of RFD 47 fails, and no test of RFD 14 or RFD 26
gives a cut that the author proposes. One pair of families passes determination 14 by its
letter. No step removes a line before the maintainer answers question 1 or question 2. Three
questions are open.

2026-12-11: a spike measured answer (a) of question 1, and it failed. The coordinator made the
determination for the maintainer: answer (b) for question 1, no for question 2, and the grouping
by the edges and the phases for question 3. RFD 14 gets determination 26. The state is published.

2026-12-12: RFD 51 turns the determinations and the binding rules of this RFD into proposals.
The maintainer rules on each one there.

2026-12-12: RFD 51 proposes to drop determination 3 and to change some binding rules of this RFD.
No such proposal supersedes this RFD before the maintainer rules on it. Until then, the text of
this RFD holds. Each line that the maintainer accepts as Dropped or Changed supersedes the
matching text of this RFD, and RFD 51 records the line.
