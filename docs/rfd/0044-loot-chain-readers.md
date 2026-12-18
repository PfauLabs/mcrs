# RFD 44: The readers of the loot chain and the cut of the predicates

- Authors: andreypfau
- State: prediscussion
- Labels: crate, rules, data

This RFD is step 7 of section "Migration" of RFD 40. It answers open questions 2 and 3 of that
RFD. It cuts `predicate` into three crates. One new crate has a witness that is admitted today,
and the second new crate is a candidate. It finds no cut that closes `loot_condition` or
`loot_table`, and it gives no design for them. It states the measured reason and the candidate
lines. Read this RFD before
you split one of the three crates, move one of their files, or add a reader of a predicate or of
a loot condition.

The state is prediscussion. Section "Determination" holds the decisions that the maintainer
delegated to the author. Section "Open questions" lists the three decisions that stay with the
maintainer. Names in this RFD drop the prefix `mcrs_minecraft_`.

## Problem

`.deslop-please.allow` holds one line of `wide-directory` for each crate of the loot chain.

| Crate | Directory | Entries of `src/` |
|---|---|---|
| `predicate` | `crates/data/variant` | 35 |
| `loot_condition` | `crates/rules/inventory` | 41 |
| `loot_table` | `crates/rules/inventory` | 18 |

RFD 40 placed the files that have one reader (its steps 5 and 6). It found no cut, because one
file of `server` is the only reader of the chain. It asked which reader comes first, and it
found no design for `loot_condition`.

RFD 14 allows no exception. RFD 26 accepts only a user that exists, and it does not accept a
count as a reason. Thus each new crate of this RFD names a production crate that exists today.

## What is known

The author read the facts at commit `3c895b1f8`. Each `cargo tree` command ran with
`CARGO_BUILD_RUSTC_WRAPPER=` in the environment.

- The users of a crate come from `cargo tree -i <crate> -e normal --workspace`.
- The stand-alone tree of a crate is the command of RFD 26, section "The checks".
- The edges between the files of a crate come from a script. It reads each `crate::` path of a
  file. The author checked in the source each edge that a step of this RFD uses.
- No lint ran and no build ran. Each count of `shallow-module` is a design count.

### The users and the trees

| Crate | Direct users | Crates in its stand-alone tree |
|---|---|---|
| `predicate` | `loot_condition`, `loot_table`, `server` | 113 |
| `loot_condition` | `loot_table`, `server` | 122 |
| `loot_table` | `server`; the example `loot_validate` | 123 |

`server` names the chain in `vanilla_blocks.rs` only. It names `LootContext` and `Tool` of
`loot_condition`, four items of `loot_table`, and `BlockHost` of `predicate`. Its tree holds
each crate of the chain. Thus no production crate builds today with one part of the chain.

No crate of the chain is generator-owned, as RFD 40 found. No open pull request touches a file
of the three crates.

### The readers that the specifications name

A specification names a reader. The code can have a place for that reader that does no work.
Such a place is a stub. The author searched for each reader that `docs/spec/` names.

| Reader | Rule | Place in a production crate today | What the place does today |
|---|---|---|---|
| The placement of a block in adventure mode | PLC-INV-003 of `block-placing.md` | `place` of `block_place_plugin.rs`, in `vanilla_block_place` | It refuses each placement in adventure mode. It does not read `can_place_on`. |
| The option `predicate` of an entity selector | ARG-ENT-015 and ARG-ENT-017 of `argument-entity.md` | `search.rs` of `command_argument_vanilla` | It checks that the entry exists. Then the option is `false` for each entity. |
| The condition `predicate` of `execute` | CMD-EX-060 of `command-execute.md` | `execute.rs` of `vanilla_command` has the conditions `block`, `loaded`, `dimension` and `entity` | The node does not exist. |
| The condition `component` of an item model | none | `item_model_eval.rs` of `item_model` | The file form holds a data component predicate. The evaluation is `false`. |
| The break of a block in adventure mode, on the client | CBK-INP-009 of `client-block-breaking.md` | none | No code reads `can_break`. |
| The lock of a container | the term "Lock" of `container-loot.md` | none | No code opens a container of a block. |
| A command that changes an item with a named modifier | none | none | No code names the registry of the item modifiers. |

The stand-alone tree of each crate with a stub holds no crate of the chain today.

| Crate with a stub | Layer | Crates in its stand-alone tree | Crates of the chain in it |
|---|---|---|---|
| `vanilla_block_place` | 6 | 345 | 0 |
| `item_model` | 7 | 258 | 0 |
| `vanilla_command` | 6 | 437 | 0 |
| `command_argument_vanilla` | 4, rules | 97 | 0 |

The item model has no specification. Its code exists, and `AGENTS.md` asks for a specification
before code. This is a gap of the specifications, and this RFD does not hide it.

### `predicate` after step 5 of RFD 40

The crate holds 34 files and `lib.rs`.

| Group | Files | It names |
|---|---|---|
| location (8) | `location_predicate`, `baked_location_predicate`, `baked_block_predicate`, `fluid_predicate`, `baked_fluid_predicate`, `light_predicate`, `location_view`, `smoke_table` | the shared files |
| item (8) | `baked_item_predicate`, `baked_component_predicate`, `baked_collection`, `baked_enchantment_predicate`, `baked_modifier_predicate`, `component_holder`, `exact_component`, `item_subject` | the shared files |
| entity (11) | `entity_predicate`, `baked_entity_predicate`, `entity_view`, `entity_flags_predicate`, `entity_tags_predicate`, `equipment_predicate`, `slots_predicate`, `movement_predicate`, `distance_predicate`, `block_host`, `predicate_tables` | location, item, the shared files |
| damage (4) | `damage_predicate`, `damage_source_predicate`, `baked_damage_source_predicate`, `damage_source` | entity, the shared files |
| shared (3) | `id_bits`, `predicate_issue`, `predicate_scratch` | nothing |

The location group and the item group have no edge between them.

The shared files:

- `id_bits.rs` (29 lines) has two functions. They read the members of an `IdSet` from
  `Registries`. `IdSet` is a type of `registries`, and `IdSet::contains` is in `tags.rs` there.
- `predicate_issue.rs` is one enum of 14 variants. Five variants belong to the location group,
  five to the item group and four to the entity and damage groups.
- `predicate_scratch.rs` is one struct of three fields. The location group reads one field, a
  buffer for the data of a block entity.

`BlockHost` is a `LocationView` over a closure, and it is the empty `EntityView`. `AGENTS.md`
says that the crate that owns a trait owns its one empty host.

**The damage predicate has no reader.** No production crate names `DamagePredicate`,
`BakedDamagePredicate` or `DamageEvent`. `loot_condition` names only `DamageSourcePredicate`,
`BakedDamageSourcePredicate` and `DamageSource`. The three items without a reader are in
`damage_predicate.rs`. Two tests of `predicate` read them. Their readers in the specification
are the advancements and the enchantment effects, and no code has them.

**The dependencies of each group.** The entity group needs `entity`, `game_mode`, `pose` and
`predicate_key`. The location group and the item group do not name them. The tree of
`item_model` holds none of `entity`, `game_mode` and `pose` today.

**The tests.** `tests/it/` has 9 modules. `location.rs` and `state_order.rs` read the location
group. `item_predicate.rs` reads the item group. `grid.rs` is a `LocationView` fixture of 120
lines. The location tests and the entity tests both use it. `location.rs` also names
`BlockHost`.

### `loot_condition` is one kernel

The crate holds 40 files and `lib.rs`, and 4223 lines. Seventeen files have fewer than 30
lines.

- **The conditions and the number providers name one another.** A condition holds a provider
  in a value check. A provider holds a condition in its conditional form. `condition_baker.rs`
  and `evaluation.rs` walk both in one recursion.
- **The baked forms are closed.** `Condition`, `IntProvider` and `FloatProvider` hold a node
  with the visibility `pub(crate)`. Only the baker builds a node.
- **Three files name most of the crate.** `condition_baker.rs` (910 lines) names 26 files.
  `evaluation.rs` (538 lines) names 10. `condition_file.rs` (364 lines) names 9.
- **The tests go through the file form.** Each test of `tests/it/` reads JSON, bakes it and
  evaluates the result.
- **Three file forms repeat a baked form.** `RangeFile` and `NumberRange`, `WeightedFile` and
  `WeightedEntry`, `ScoreTargetFile` and `ScoreTarget` have the same shape. Only the type of
  the element is different.

The groups of its files, from the edges:

| Group | Files | Count |
|---|---|---|
| context and host | `context_param`, `context_params`, `loot_context`, `tool`, `loot_world`, `score_view`, `weather_view`, `environment_view` | 8 |
| file forms | `condition_file`, `provider_form`, `range_file`, `distribution_file`, `score_target_file`, `keyed_file`, `set_file`, `tag_name`, `entity_target`, `environment_read`, `attribute_check` | 11 |
| baked forms and evaluation | `condition`, `int_provider`, `float_provider`, `node`, `number_range`, `value_check`, `weighted_entry`, `score_target`, `enchanted_bonus`, `evaluation`, `loot_inputs`, `named_entries`, `entry_kind` | 13 |
| bake | `condition_baker`, `named_bake`, `named_source`, `member_kind`, `bake_report`, `condition_problem`, `loot_registries_missing`, `add_loot_conditions` | 8 |

### `loot_table`

The crate holds 17 files and `lib.rs`. `baker.rs` (888 lines) and `loot_table_file.rs` (381
lines) each hold the table part and the modifier part, as RFD 40 found. No reader of the
specifications takes the modifiers without the tables and has a stub.

### What `shallow-module` counts

The author read the rule in the source of `deslop-please` 0.2.0. A crate fails when each of
these conditions is true.

- Code outside the crate uses more than 7 of its functions.
- The list of the things that it shows, or the list of the functions of one thing, is longer
  than 7.
- It hides no more functions than it shows.

A function of a trait implementation is not in the count. A wrapper is not in the count.

### What `wide-directory` counts

The lint counts each directory, and a group directory is one of them. `crates/data/item` holds
11 crates and `crates/data/variant` holds 14. `crates/data/block` holds 5.

### Other texts that name the files

- `docs-site/src/content/docs/en/plugins/inventory.mdx` names `predicate/src/component_holder.rs`.
- `docs-site/src/content/docs/en/crates/overview.mdx` names the manifest of each of the three
  crates. The Russian page has a row for `predicate`.
- `docs/crates.md` lists each crate.

## Determination

The maintainer delegated these decisions. The author decided them on 2026-12-10.

1. **A reader is admitted only when four conditions are true.** A rule id of a specification
   names it. A production crate holds its place today. This RFD names the items that it calls.
   The stand-alone tree of that crate holds no crate of the chain today, and the layer check
   allows the new edge. The reason is RFD 26: an RFD does not invent a user.
2. **The answer to open question 2 of RFD 40 is no.** The lines do not wait for a second reader
   with no date. Three readers have a place in the code today. Their order is: the placement in
   adventure mode, then the condition `component` of the item model, then the option
   `predicate` of the selector.
   - The first reader is first because it has a rule, and RFD 40 lists no file of its group
     among the files that RFD 30 changes.
   - The second reader waits for a rule and for step 11 of RFD 30.
   - The third reader gives no cut. It gives the boundary between `loot_condition` and
     `loot_table` its first witness.
3. **`predicate` becomes three crates.** The new crates are `location_predicate` and
   `item_predicate`. The remainder keeps the name. `location_predicate` has an admitted witness.
   `item_predicate` is a candidate, because its reader has no rule: it fails the first
   condition of determination 1.
4. **Each shared file gets an owner. No crate holds the three shared files.** Such a crate has
   no abstraction, and RFD 14 refuses a crate for a helper.
5. **`BlockHost` moves with `LocationView`.** The implementation of `EntityView` for it stays in
   `entity_view.rs`, with the trait.
6. **The answer to open question 3 of RFD 40: no reader gives `loot_condition` a cut today.**
   Each reader of the specifications evaluates a condition, and the conditions and the number
   providers are one recursion. One line is a candidate: the evaluation without the bake. It
   does not close the crate alone. Section "The loot kernel" gives the counts.
7. **This RFD gives no design that closes `loot_condition` or `loot_table`.** The two lines
   stay until the RFD of step 8. This is an order of work, as determination 12 of RFD 14 is. It
   is not an allowance. Open question 1 asks the maintainer for the direction. RFD 46 names
   the four works that the RFD of step 8 waits for.

## Proposal

### The crates

| Crate | Layer | Directory | Entries of `src/` | It holds |
|---|---|---|---|---|
| `location_predicate` | 4, data | `crates/data/block` | 11 | The location, block, fluid and light predicates, the view of a position, and the host over a closure |
| `item_predicate` | 4, data | `crates/data/item` | 11 | The item predicate, the data component predicates and the collection predicate |
| `predicate` | 4, data | `crates/data/variant` | 14 | The entity predicate, its parts, the view of an entity, and the damage source predicate |

`crates/data/item` then holds 12 crates, and `crates/data/variant` keeps 14. An earlier text
of this RFD put `item_predicate` in `crates/data/variant`, because it counted 15 crates in
`crates/data/item`. That count is not correct: the directory holds 11 crates.

### `location_predicate`

The files are the 8 files of the location group, `block_host.rs`, a new `location_issue.rs` and
`lib.rs`.

- `LocationIssue` holds the five variants of the location group. Its text does not change.
- The two functions of `id_bits.rs` become one method of `IdSet`, in `tags.rs` of `registries`.
  It gives `None` when the tags are not loaded. Each caller makes its own issue from `None`.
  The reason is that the function is a property of `IdSet`, and `registries` owns that type.
- `BakedBlockPredicate::matches` and `BakedLocationPredicate::matches` take the buffer for the
  data of a block entity as `&mut NbtCompound`. `AGENTS.md` says that a scratch buffer belongs
  to the caller. Thus the crate needs no scratch type.

**The witness is `vanilla_block_place`.** PLC-INV-003 says that `can_place_on` must match the
block at the clicked position. The placement tests one block state against a list of block
predicates. It needs the block predicate and no entity, item or damage predicate. After the
cut, its tree holds `location_predicate` and does not hold `predicate`.

The placement calls `BakedBlockPredicate::bake` and `BakedBlockPredicate::matches_state`. A
bake fills a bit set over each block state. Thus step 1 states where the baked list of a held
stack lives and when the code builds it again. The step adds no free function over the type
`BlockPredicate` of `item`, because that is a property of a type in a user crate.

`baked_block_predicate.rs` reads the type `BlockPredicate` of `item`. Step 8 or step 11 of
RFD 30 can change the type of that input. The cut does not run at the same time as those steps.

### `item_predicate`

The files are the 8 files of the item group, a new `item_predicate_issue.rs` and `lib.rs`.
`ItemSubject` moves with them. `loot_condition` and `loot_table` name `BakedItemPredicate` and
`ItemSubject` from the new crate.

**The witness is `item_model`.** Its file form holds a data component predicate, and its
evaluation of the condition `component` is `false` today. No rule of a specification names this
reader, so it is not admitted today. The evaluation needs the test of a
data component predicate on a stack. It needs no entity and no position. After the cut, its
tree holds `item_predicate` and does not hold `predicate`, `entity`, `game_mode` or `pose`.

This cut is a candidate until two things are true. A specification has a rule for the
condition `component`. Step 11 of RFD 30 is merged, because RFD 30 changes each file of the
item group. The cut RFD of that time counts the files again.

### The remainder of `predicate`

After the two cuts the crate holds 16 files and `lib.rs`. That is two more than the limit.

`damage_predicate.rs` has no reader. RFD 26, section "The leaf rules", gives the rule for a
library with a specification and no user: the maintainer plans a user, or the code leaves the
workspace and its specification stays. Open question 2 asks for that decision.

When `damage_predicate.rs` leaves, determination 9 of RFD 14 applies to two more files.
`damage_source_predicate.rs` is then the only file that names `BakedDamageSourcePredicate`, and
`DamageSource` has one file that names it. The three files become `damage_source_predicate.rs`.

The crate then holds 13 files and `lib.rs`: `entity_predicate`, `baked_entity_predicate`,
`entity_view`, `entity_flags_predicate`, `entity_tags_predicate`, `equipment_predicate`,
`slots_predicate`, `movement_predicate`, `distance_predicate`, `predicate_tables`,
`damage_source_predicate`, `predicate_issue` and `predicate_scratch`.

`PredicateIssue` keeps the four variants of the entity and damage groups. It gets one variant
for a `LocationIssue` and one for an `ItemPredicateIssue`.

`predicate` holds 25 entries after the cut of `location_predicate`. It keeps that count, and
its line, until three things are true: the rule of step 4 exists, step 11 of RFD 30 is merged,
and open question 2 has an answer.

### The pairs

Determination 15 of RFD 14 asks for a witness of each pair.

| Pair | Edge | Witness |
|---|---|---|
| `location_predicate` and `item_predicate` | none | `vanilla_block_place` takes the first and not the second |
| `location_predicate` and `predicate` | `predicate` names the location crate | `vanilla_block_place` takes the lower part and not the upper part |
| `item_predicate` and `predicate` | `predicate` names the item crate | `item_model` takes the lower part and not the upper part; a candidate |

No new crate is the witness of another new crate. The layer check of `xtask` allows an edge
from a crate of `render` or of `vanilla` to a crate of `data`.

### The counts of `shallow-module`

| Crate | Functions | Shown, by design | Result by design |
|---|---|---|---|
| `location_predicate` | about 31 | about 9: three bakes, two tests of `BakedBlockPredicate`, one of `BakedLocationPredicate`, one of `SmokeTable`, two constructors of `BlockHost` | It hides 22. It passes. |
| `item_predicate` | about 16 | about 4 | It shows fewer than 8. It passes. |
| `predicate` | about 60 | about 9 | It hides more than it shows. It passes. |

The pull request of each cut gives the count of the lint.

### The loot kernel: no cut closes it

The author tested each line of `loot_condition` against the readers and against the rules.
The column "Counts" gives the entries of the lower part and of the remainder, with `lib.rs`
in each.

| Line | Counts | Result | Reason |
|---|---|---|---|
| The conditions and the number providers | none | No line exists | They name one another, and one recursion walks both |
| The evaluation, without the bake | 22 and 20 | A candidate | After step 7 a crate can evaluate a condition that another crate baked. The line alone closes nothing |
| The file forms, without the bake | 13 and 29 | No witness | No production crate reads a file form and does not bake it. The profiles of RFD 26 refuse no cost of the kernel |
| The context and the host, without the evaluation | 9 and 33 | No witness today | `server` builds the context and rolls the table in one file |
| A layout with one file for each concept and no cut | 34 | Not enough | The baker and the evaluation are one type each, and their file names each small type |

Thus no reader gives `loot_condition` a cut today. Each reader of the specifications evaluates
a condition: the selector, `execute`, a container, a death, an enchantment effect. Each takes
the conditions, the providers, the context and the host.

**The candidate.** The line "the evaluation without the bake" gives three parts when the
context is a part of its own.

| Part | Files | Entries |
|---|---|---|
| The context and the host | the 8 files of the group | 9 |
| The baked forms and the evaluation | the 13 files of the group, and `environment_read`, `attribute_check` and `entity_target`, which a node holds | 17 |
| The file forms and the bake | 5 file forms, the 8 files of the bake | 14 |

The third count is true only after one change of design. `RangeFile`, `WeightedFile` and
`ScoreTargetFile` end, and `NumberRange`, `WeightedEntry` and `ScoreTarget` get a type
parameter and the file form.

The candidate is not a cut, for four reasons.

- The second part holds 17 entries. No measurement gives the two that it must lose.
- The pair of the first and the second part needs a crate that builds a context, or implements
  a view, and does not evaluate. No such crate exists.
- The pair of the second and the third part needs a crate that evaluates and does not bake.
  `vanilla_command` is that crate only if step 7 puts the bake in another crate.
- The baker builds each node from outside the crate of the node. Thus the node types and about
  10 structs become public, and each struct gets a constructor. The author did not count
  `shallow-module` for that surface. The tests that read JSON, bake it and evaluate it sit in
  the upper crate, as the tests of step 2 do.

**`loot_table`.** The same line exists there: the roll without the bake. The roll part is
`table`, `modifier`, `set_attribute`, `work_stack`, `item_rules`, `loot_scratch` and
`keyed_seed`, with 8 entries. The bake part is the other 10 files, with 11 entries.
`loot_tables.rs` holds the bake and the roll in one type, and it must divide. The witness is a
crate that rolls a table and does not bake it. `server` does both in one file, so no witness
exists. The line by the modifiers has no reader with a stub.

**The cause.** The kernel has four phases: the file form, the bake, the node and the
evaluation. Each phase is one large file. Each small type is a parameter in two or three of
them, so determination 9 of RFD 14 keeps it in its own file. Forty files follow from about
twelve concepts. One reader holds each phase, so no phase has a user of its own.

**What this RFD does not give.** It gives no design that closes `loot_condition` or
`loot_table`. A design needs the facts of step 7 and a build, because the count of a new form
is not known before the files exist. Step 8 starts from the three-part table and from the two
parts of `loot_table`.

**Replaced.** The RFD 46 note of 2026-12-10, "the cut of `loot_condition` has a design", replaces
this section. It cuts `loot_condition` into the context, the nodes and the evaluation, and into
the file forms and the bake. It answers the four reasons above: the lower part holds 15
entries, the cut has two parts, `loot_table` is the crate that evaluates and does not bake,
and the node types are public.

### The changes to RFD 40

RFD 40 is in prediscussion. This RFD changes these texts, each with its reason.

| Text of RFD 40 | Change | Reason |
|---|---|---|
| Section "The loot chain has one reader" | Added: three readers have a place in the code | The author of RFD 40 searched for a user of the crates. A stub names no crate of the chain, so that search did not find it |
| Option "Cut `predicate` into its four groups now" | The location group and the item group are cut. The entity group and the damage group stay together | `vanilla_block_place` and `item_model` do not hold `loot_condition` |
| Section "The changes to RFD 26", row of step 5 | The crate waits only when no reader has a place in the code | A stub with a rule is a user that the maintainer plans, by the first case of the leaf rules |
| Step 7 and open questions 2 and 3 | They point to this RFD | This RFD holds the answers |

## Migration

Each step is one pull request and one implementer job. A step of the type `refactor` changes no
behaviour and leaves no re-export of a moved item. Each step that adds or moves a crate updates
`docs/crates.md` through the command `crate-map`.

1. **The placement in adventure mode reads `can_place_on`.** Type `feat`. It waits for nothing.
   Its status is: in progress. The rules PLC-INV-010 to PLC-INV-015 of `block-placing.md` close
   the gaps of the first attempt, and the host of byte components (`Values` on the stack host)
   exists.
   - Crates: `vanilla_block_place`, `predicate`.
   - `place` refuses in adventure mode unless a block predicate of `can_place_on` passes for the
     clicked block (PLC-INV-003, PLC-INV-010, PLC-INV-012). It uses the bake and `matches_state`
     of `BakedBlockPredicate`. The held stack gives the component through `Holds` on the stack
     host. A private view of `vanilla_block_place` reads the fields `blocks`, `state` and `nbt`
     of each element through the cursor, builds a `BlockPredicate` with no matchers, and bakes
     it. The step adds no free function over `BlockPredicate`.
   - The owner of the baked list: no one. Each request bakes the list again and drops it
     (PLC-INV-015). The test reads the current state and the current block entity, so no cache
     can be stale.
   - A bake error, or a value that the cursor cannot read, makes the entry fail. PLC-INV-013
     puts the decode errors in the reader of the component, so a held item has none.
   - The block entity at the clicked position is read only when an entry has `nbt`, and it is
     the saved data of PRED-BLK-003 (PLC-INV-014). A position that this request has changed has
     no block entity for the test.
   - Entries: no change. `vanilla_block_place` takes the whole `predicate` in this step.
   - Tests: only where a test can fail because of our code. One table over PLC-INV-003 and PLC-INV-010 to
     PLC-INV-014, in `vanilla_block_place`.
   - Conflicts: step 7 of RFD 30, which moves each reader of a component to a typed view. Each
     open change of `block_place_plugin.rs`.
2. **`location_predicate`.** Type `refactor`. After step 1.
   Its status is: in progress. Step 1 has merged, so the witness exists.
   - The method of `IdSet` is `members`. It gives the ids of the set as a `Vec`, or `None` when
     the tags are not loaded. A caller that needs a bit set collects the ids itself.
   - `PredicateIssue` gains one variant that holds a `LocationIssue`, and it drops the five
     location variants.
   - Crates: `predicate`, the new `location_predicate`, `registries`, `loot_condition`,
     `server`, `vanilla_block_place`.
   - Files: move the 8 files of the location group and `block_host.rs`. Add
     `location_issue.rs`. Move the implementation of `EntityView` for `BlockHost` into
     `entity_view.rs`. Remove `id_bits.rs`, and add the method to `IdSet`.
   - `loot_condition` names `LocationPredicate`, `BakedLocationPredicate`,
     `BakedBlockPredicate`, `LocationView`, `SmokeTable` and `BlockHost` from the new crate.
     `server` names `BlockHost` from it. The manifest of `vanilla_block_place` names the new
     crate and not `predicate`.
   - Tests: `location.rs`, `state_order.rs` and `grid.rs` move to the new crate. The helper
     functions of `grid.rs` that name no item of the chain move to `registry_fixtures`
     (determination 19 of RFD 14). The entity tests set five fields of the grid: the blocks,
     the fluid, the block light, the sky light and the sky light level. The fixture `Crowd` of
     `predicate` holds those five fields itself. Open question 3 asks if that is correct.
   - Entries: `predicate` 35 to 25; `location_predicate` 11; `registries` 15, no change.
   - Witness: the tree of `vanilla_block_place` holds `location_predicate` and not `predicate`.
   - Texts: `crates/overview.mdx` of `docs-site`, in English and in Russian.
   - Conflicts: step 10 of RFD 30 through `lib.rs` of `predicate`, and steps 8 and 11 of RFD 30
     through the input type of `baked_block_predicate.rs`. This step merges before step 8 of
     RFD 30 starts. Each open change of `registries`, which is a hub. Step 3. Step 7, through
     `vanilla_blocks.rs` of `server`.
3. **The damage predicate.** Type `refactor`. After open question 2 has an answer.
   - Crates: `predicate`.
   - Files: `damage_predicate.rs` leaves the workspace, and the git history is its archive. The
     tests that name `DamagePredicate`, `BakedDamagePredicate` or `DamageEvent` leave with it.
     The tests of `DamageSourcePredicate` stay. `baked_damage_source_predicate.rs` and
     `damage_source.rs` move into `damage_source_predicate.rs`.
   - Entries: 25 to 22, or 35 to 32 when this step runs before step 2.
   - Conflicts: step 2 through `lib.rs` and through `tests/it/`.
4. **The rule for the condition `component` of an item model.** A specification job.
   - The specification author writes the rule, with its experiment. The implementer does not
     open the reference.
   - It waits for nothing. It touches no code.
5. **The item model evaluates the condition `component`.** Type `feat`. After step 4, and
   after step 11 of RFD 30.
   - Crates: `item_model`, `predicate`.
   - The bake of an item model bakes the data component predicate. `Evaluator::condition`
     tests the stack with it.
   - Entries: no change.
   - Checks: a run of the skill `run-client`, because `item_model` is a render crate.
   - Conflicts: steps 10 and 11 of RFD 30, which change `item_model_eval.rs` and the item group.
6. **`item_predicate`.** Type `refactor`. After steps 2, 3 and 5.
   - Crates: `predicate`, the new `item_predicate`, `loot_condition`, `loot_condition_bake`,
     `loot_table`, `loot_table_bake`, `item_model`, `item_shape` and `registry_fixtures`.
   - The new crate `item_predicate` goes in `crates/data/item`. `item_shape` stays in
     `crates/data/stack`.
   - Files: move the 8 files of the item group and `saved_leaf.rs` with `git mv`. Add
     `item_predicate_issue.rs`. `tests/it/item_predicate.rs` moves with them.
   - `PredicateIssue` drops the variants of the item group and gains one variant that holds an
     `ItemPredicateIssue`. The text of each issue does not change.
   - `saved_leaf.rs` has two functions that the entity predicate also reads: the optional
     value and the integer bounds. They become two functions of `ValueView` in `item_shape`,
     beside `ValueView::of`, and they give the types of `item_shape`. Each caller makes its own
     bounds from them. Step 2 gives the precedent: the function of `id_bits.rs` became a method
     of `IdSet`, the type that owns the data. A method of `ValueRef` makes `ValueRef` read
     `ValueView`, and the lint reports a `tangle`. The rest of `saved_leaf.rs` has only item
     readers, so it moves.
   - Tests: the tests of `predicate` and of `item_predicate` read the same item table, the same
     sword and the same name lookup over the test registries. These fixtures name no item of
     the chain, so they go to `registry_fixtures`.
   - Entries: `predicate` 23 to 14; `item_predicate` 11; `item_shape` 15, no change;
     `crates/data/item` 11 to 12.
   - Witness: the normal closure of `item_model` holds `item_predicate` and none of
     `predicate`, `entity`, `game_mode` and `pose`. The closure of `vanilla_block_place` holds
     `location_predicate` and not `item_predicate`.
   - Texts: `plugins/inventory.mdx` of `docs-site`, which names `component_holder.rs`.
   - The step removes the line of `predicate` from `.deslop-please.allow`.
   - Conflicts: step 11 of RFD 30 through `condition_file.rs` and through the item group.
7. **The selector evaluates the option `predicate`, and `execute` gets its condition.** Type
   `feat`. It waits for nothing.
   - Crates: `command_argument_vanilla`, `vanilla_command`, `server`.
   - The search asks its host for the result of a named condition (ARG-ENT-015). `execute` gets
     the node of CMD-EX-060. The host evaluates with the entity as `this`.
   - Entries: no change. The step gives no cut.
   - Result for the design: the pull request states which crate implements the views for an
     entity, which crate evaluates, and which crate bakes. The RFD of step 8 reads those facts.
   - The step needs a host over the entities of a world. If that host is more than one job,
     the implementer divides the step and reports it.
   - Conflicts: each open change of `execute.rs` or of the selector. Step 2, through `server`.
8. **The loot kernel.** It gets its own RFD, by step 6 of RFD 26. It starts from the three
   parts of `loot_condition` and the two parts of `loot_table` of section "The loot kernel",
   and from the facts of step 7. The RFD has a build of the new form in a worktree, and it gives
   each count from that build. It has no implementer job before open question 1.

Steps 1, 4 and 7 touch different crates and can run at the same time. The lines of
`loot_condition` and `loot_table` stay after step 7.

The checks of each step:

- `cargo nextest run -p <crate>` for each crate that the step touches;
- `deslop-please --lang rust --allow .deslop-please.allow` reports no new finding;
- the stand-alone tree of the witness that the step names;
- `ls <crate>/src | wc -l` gives at most 15 for each new crate;
- a search of `docs-site` and `docs/spec` for each moved file.

## Options not chosen

- **A crate for `id_bits`, `predicate_issue` and `predicate_scratch`.** It holds no abstraction.
  RFD 14, determination 24, refuses a crate for a helper.
- **`item_predicate` in `crates/data/variant`.** `crates/data/variant` then holds 15 crates,
  and `crates/data/item` holds 11.
- **A public function of `item_predicate` for the optional value and the integer bounds.** The
  two functions read a value of `item_shape`, so they are properties of that type.
- **A cut of the damage group from the entity group.** No reader takes the entity predicate
  without the damage source predicate. `loot_condition` takes both.
- **A new crate as the witness of another new crate.** For example, a part of `loot_condition`
  that takes one group of `predicate`. Each such part still reaches only `server`, so no build
  changes. RFD 14, determination 16, refuses it.
- **A new crate that implements the host, named as a witness now.** The crate does not exist.
  Step 7 shows if a production crate has that role.
- **The cut of `loot_condition` into three parts now.** The second part holds 17 entries, and
  two pairs have no witness. Section "The loot kernel" keeps it as the candidate of step 8.
- **A merge of the small files of `loot_condition` by hand.** A merge for the count is not a
  design. RFD 26 refuses it.
- **The lock of a container, or the break in adventure mode on the client, as a witness.** No
  production crate has a place for them today.
- **The grid fixture in a fixtures crate.** That crate depends on `location_predicate`, and the
  tests of `location_predicate` use it. This is a dev-dependency cycle.
- **`loot_validate` or a profile as a witness.** RFD 40 gives the reasons.

## Open questions

1. **The loot kernel.** This RFD gives no design that closes `loot_condition` or `loot_table`.
   Does the maintainer accept that step 8 is an RFD with a build, after step 7? The candidate
   needs a crate that bakes and a crate that evaluates. Does the maintainer want the bake of
   the loot registries in a crate of its own, outside `server`?
2. **The damage predicate.** It has a specification and no reader. Does the maintainer plan a
   reader, or does `damage_predicate.rs` leave the workspace? Without step 3, `predicate` ends
   with 17 entries after step 6, and its line stays.

   Determined on 2026-12-11: no reader is planned. `damage_predicate.rs` leaves the workspace,
   as the rule "The leaf rules" of RFD 26 says. The specification `predicates.md` stays. The git
   history is the archive, and no branch holds the file.

3. **The grid fixture.** The location tests and the entity tests both use it. A fixtures crate
   for it makes a dev-dependency cycle with `location_predicate`. Step 2 repeats five fields in
   `Crowd`. Does the maintainer accept that, or does the grid get another owner?

   Determined on 2026-12-11: the grid fixture stays as it is in the code. No fixtures crate is
   made, because it makes a dev-dependency cycle with `location_predicate`. `Crowd` keeps its
   five fields.

Open points that the author did not measure:

- No build ran. The count of `shallow-module` of each crate is a design count.
- `condition_baker.rs` has `tag_members`, a read of the members of a tag by name. It can use
  the new method of `IdSet`. The author did not compare the two in detail.
- The count of `shallow-module` for the candidate of the loot kernel.
- The count of the item group after RFD 30 is not known.
- `modifier_parts.rs` of `loot_table` and `entity_target.rs` of `loot_condition` each have an
  enum `EntityTarget`. The author did not compare them.
- `list_operation.rs` of `loot_table` has two functions that look like `NonEmpty` and `Bounded`
  of `codec`. The author did not compare them.
- The item model has no specification. Step 4 writes one rule and not the domain.

## What would reopen this

- A build of step 1 shows that the placement needs an item of the entity group. Then
  `vanilla_block_place` is not a witness.
- RFD 30 changes its steps 10 and 11, or it moves the item group out of `predicate`.
- The rule of step 4 says that the condition `component` needs an entity or a position.
- A production crate reads a file form of the loot chain and does not bake it.
- The pull request of step 7 shows a production crate that implements the views and does not
  evaluate. Then the line "the context and the host" has a witness.
- The lint of a cut reports `shallow-module` for a crate of the table "The counts".
- A crate is added to `crates/data/variant` before step 6.
- The component matchers of a block predicate get a real test. Today a block predicate with a
  matcher is `false`. A real test names the item group, so `location_predicate` then names
  `item_predicate`, and `vanilla_block_place` holds both.
- Step 7 puts the bake of the named conditions into the crate that evaluates them. Then the
  candidate of the loot kernel has no witness.

## Objections

The review pass of RFD 1 did not run. No objection is recorded.

## References

- RFD 2: Mission, principles and values. `docs/rfd/0002-mission-principles-values.md`.
- RFD 14: The crate rule and the sub-group directories of a layer.
  `docs/rfd/0014-crate-rule-and-layer-groups.md`.
- RFD 26: The cut criteria for a crate that has no witness.
  `docs/rfd/0026-crate-cut-criteria.md`.
- RFD 30: The item component shapes. `docs/rfd/0030-item-component-shapes.md`.
- RFD 40: Cut the block simulation, the path search and the loot chain.
  `docs/rfd/0040-rules-cut.md`.
- `docs/spec/block-placing.md`, `docs/spec/argument-entity.md`, `docs/spec/command-execute.md`,
  `docs/spec/predicates.md`, `docs/spec/loot-conditions.md`, `docs/spec/container-loot.md`,
  `docs/spec/client-block-breaking.md`.

## Status

2026-12-10: first text. The author measured the facts at commit `3c895b1f8`. `predicate` gets
a cut into three crates. `location_predicate` has an admitted witness, and `item_predicate` is
a candidate. `loot_condition` and `loot_table` get no design here: one candidate line is
recorded, and it does not close them. No determination of the maintainer exists.

2026-12-10: the section "The loot kernel: no cut closes it" is replaced by the RFD 46 note
"the cut of `loot_condition` has a design". `loot_condition` gets a cut into two crates with a
witness.

2026-12-11: the maintainer determines open questions 2 and 3. `damage_predicate.rs` leaves the
workspace and its specification stays. The grid fixture stays as it is, with no fixtures crate.
