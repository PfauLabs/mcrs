# RFD 46: The rest of the item chain: `item`, `loot_condition`, `loot_table` and `engine_item`

- Authors: andreypfau
- State: prediscussion
- Labels: crate, item, inventory

This RFD gives the plan for four `wide-directory` lines that no RFD designed: `item/src/`,
`loot_condition/src/`, `loot_table/src/` and `engine_item/src/`. It gives `engine_item` a cut
into four crates with measured witnesses. It finds that `item/src/` needs no cut: the deletion
of the first item model removes the line. It finds no cut with a witness for the two loot
crates, and it names the gates that the loot kernel RFD waits for. Read this RFD before you
split one of the four crates or move one of their files.

The state is prediscussion. The lead decided open questions 4, 5 and 6 for the maintainer.
Names in this RFD drop the prefix `mcrs_minecraft_`.

## Problem

`.deslop-please.allow` holds 23 lines. RFD 14 allows no exception, and RFD 26 gives the
criteria of a cut. Four lines of the item chain have no design. RFD 30, section "The lines of
`.deslop-please.allow` of the item chain", lists them.

| Directory | Entries of `src/` | Text that leaves it open |
|---|---|---|
| `crates/data/item/mcrs_minecraft_item/src/` | 17 | RFD 30: "No step of this RFD states a count" |
| `crates/rules/inventory/mcrs_minecraft_loot_condition/src/` | 41 | RFD 44, determination 7 |
| `crates/rules/inventory/mcrs_minecraft_loot_table/src/` | 18 | RFD 44, determination 7 |
| `crates/engine/player/mcrs_minecraft_engine_item/src/` | 59 | RFD 30, section "The edits to the specification" |

## What is known

The author read the facts at commit `151dcb4f7`. No build ran.

- The entries come from `ls <crate>/src | wc -l`.
- The users of an item come from a search for `<crate>::` in `crates/`, `tools/`, `src/` and
  `examples/`. A file under `tests/` or `benches/` counts as a dev-dependency.
- The edges between the files of a crate come from a script. It reads each top-level item
  name of a file and finds each other file that names it. A method name is not in the count.
  The author checked in the source each edge that a step of this RFD uses.
- The stand-alone tree of a crate is the command of RFD 26:
  `cargo tree -p X -e normal --config 'resolver.feature-unification="selected"'`. Each run had
  `CARGO_BUILD_RUSTC_WRAPPER=` and `CARGO_BUILD_RUSTC_WORKSPACE_WRAPPER=` in the environment.

### `item` holds two models

`item/src/` holds the first item model and the item definitions. RFD 8 and issue #1114 delete
the first model. RFD 30 deletes the second model, `item_component`, in its step 8.

| Group | Entries | Readers outside the crate |
|---|---|---|
| The first model: `component/`, `kind.rs`, `patch.rs`, `stack.rs`, `hash_ops.rs` | 5 | `protocol_clientbound`, `protocol_field`, `block_entity`, `vanilla_inventory_persistence`, `replication`, `vanilla_item_entity`, `engine_registries`, `client`, `client_entity`, `entity_visual`, `inventory_client`, `predicate`, `loot_condition`, `loot_table` and others |
| The helpers of the first model: `component_value_seed.rs`, `map_only.rs`, `unit_map.rs`, `wire.rs` | 4 | none. Only the files of the first row name them |
| The test support of the first model: `harness.rs`, `harness/`, `fixtures/` | 3 | the tests of `protocol_clientbound`. `fixtures/` holds `hash_ops.json` |
| The definitions and the leaves: `lib.rs`, `definition/`, `dialog.rs`, `inventory.rs`, `item_hover_map.rs` | 5 | `engine_registries`, `item_registries`, `game_registries`, `client`, `client_gui`, `client_world`, `chat_client`, `server` and others |

- RFD 8, section "Migration", states the deletions. Step 3 of #1114 deletes `ProtoStack`.
  Step 4 moves `block_entity`, `vanilla_inventory` and the loot tables off `ItemStackValue`,
  `ItemStackWithSlot` and `ComponentPatch`. Step 5 deletes `component/`, `patch.rs` and
  `stack.rs`. `hash_ops` goes with the last type that has no model.
- `kind.rs` holds `ItemComponentValue` and `for_each_data_component!`. They are the sum of the
  first model, so they end in step 5 of #1114.
- `Template` in `stack.rs` is the item of a hover event. The alias `Text` in `lib.rs`,
  `dialog.rs` and `item_hover_map.rs` name it. About 40 crates name `item::Text`.
- RFD 30, section "The changes to RFD 8", changes the owner of the patch and the stack. It
  does not change these deletions.
- `predicate` reads `ItemPredicate`, `ComponentPredicate` and the other types of
  `component/predicate.rs`. Step 11 of RFD 30 ends that decoder. Thus step 5 of #1114 cannot
  merge before step 11 of RFD 30. RFD 8 states the same order through #1108.

Some types of `component/` have readers that do not read a stack. They need an owner before
step 5 of #1114.

| Type | Readers outside `item` | Owner of the type after the move |
|---|---|---|
| `SwingAnimationKind` | 14: `protocol_clientbound`, `replication`, `replication_codec`, `engine_edge`, `engine_mob`, `engine_physics`, `engine_player`, `engine_player_flow`, `engine_player_swing`, `engine_entity_motion_replication`, `probe_trace`, `server`, `vanilla_block_place`, `vanilla_swing` | open question 2 |
| `EquipmentSlot`, `EquipmentSlotGroup` | `client`, `entity_visual`, `entity_view`, `enchantment`, `predicate`, `loot_condition`, `loot_table`, `protocol_clientbound` | `item_equipment` of RFD 30, step 7 |
| `MinMaxBounds` | `predicate`, `worldgen_structure` | `value_provider`. `item` only re-exports it today |
| `InstrumentValue`, `JukeboxSong` | `game_registries`, `registry_fixtures`, `client` | `instrument` |
| `TrimMaterial`, `TrimPattern`, `TrimPatternRef` | `game_registries`, `item_model`, `protocol_clientbound` | `trim` |
| `PaintingVariantValue` | `game_registries`, `registry_fixtures`, `creative_content` | `item`, as the flat file `painting_variant_value.rs` |
| `DyeColor` | `protocol_clientbound`, `protocol_field`, `item_model` | `item`, as the flat file `dye_color.rs` |
| `RgbInt`, `ArgbInt` | `protocol_clientbound`, `item_model`, `particle`, `loot_table_bake` | `codec`. `item` only re-exports them today |
| `GlobalPos` | `protocol_clientbound`, `protocol_field` | open question 3 |

### `engine_item` is four groups

The crate holds 58 files and `lib.rs`, and 3241 lines. The edges give four groups.

| Group | Files | Count |
|---|---|---|
| S: the slots and the stack entities | `slots`, `slot_ref`, `slot_changed`, `selected`, `in_slot`, `occupant`, `equipped`, `capacity`, `placement`, `give`, `gift`, `given`, `merge_into`, `dropped`, `consume`, `store`, `load_inventory`, `holder_commands_ext`, `stack_commands_ext`, `item_commands_ext`, `spawn_stack`, `stacks`, `stack_rows`, `row`, `row_mask`, `cells`, `column`, `item_columns`, `item_components`, `component_state`, `effective`, `removed`, `undecoded`, `item_set`, `register_error`, `item_plugin`, `item_app_ext` | 37 |
| G: the gates and the slot policy | `gate`, `gate_fn`, `gate_id`, `gate_query`, `slot_gates`, `slot_access`, `slot_policy` | 7 |
| Q: the request values | `request`, `request_id`, `request_kind`, `request_source`, `request_purpose`, `request_sources` | 6 |
| C: the commit of a request | `commit`, `request_check`, `refusal`, `denial`, `request_result`, `request_drop`, `inventory_requests`, `inventory_set` | 8 |

`request_sources.rs` is in Q because it is the one file that builds a `RequestSource`. The
field of `RequestSource` is `pub(crate)`.

- No file of S names an item of G, Q or C, with three exceptions. `item_plugin.rs` registers
  `RequestScratch`, `RequestDrop` and `RequestResult`. `item_app_ext.rs` has one method for
  each group: `register_item_component` (S), `register_slot_gate` (G) and
  `allocate_request_source` (C). `HolderCommandsExt` has `request`, which calls `commit`.
- G names only `SlotRef`, `SLOT_LIMIT` of `capacity` and `RegisterError` of S. Q names only
  `SlotRef` and `RegisterError` of S. C names S, G and Q.
- C calls five items of S that are `pub(crate)` today: `capacity`, `Placement` with `of` and
  `apply`, `write_slot_changed`, `spawn_stack` and `InSlot::new`. `apply`, `spawn_stack` and
  `InSlot::new` write a slot or a stack outside the request path. G reads `SLOT_LIMIT`, which is `pub(crate)` today.
- `inventory_transaction` is a dependency of G (`gate.rs`, `gate_fn.rs`), Q (`request.rs`) and
  C (`commit.rs`). No file of S names it.

The users of each group:

| User | Names | Holds |
|---|---|---|
| `engine_inventory_menu` | `SlotRef`, `Slots` | S |
| `vanilla_swing` | `Selected`, `Slots` | S |
| `vanilla_block_place` | `Selected`, `Slots`, `StackCommandsExt` | S |
| `vanilla_item_launch` | `StackCommandsExt` | S |
| `vanilla_falling_block` | `ItemCommandsExt` | S |
| `vanilla_item_entity` | `Dropped`, `GateQuery`, `ItemCommandsExt`, `Selected`, `SlotPolicy`, `SlotRef`, `Slots`, `StackCommandsExt`, `Stacks` | S, G |
| `engine_inventory_click` | `Gate`, `GateQuery`, `Request`, `RequestId`, `SlotAccess`, `SlotPolicy`, `SlotRef`, `Slots`, `Stacks` | S, G, Q |
| `player_holders` | the names of `engine_inventory_click`, `Selected`, `register_slot_gate`, `load_inventory` | S, G, Q |
| `inventory_predict`, `inventory_server`, `vanilla_inventory` | `Request`, `RequestResult`, `RequestDrop` or `InventoryRequests`, and `.request(..)` | S, G, Q, C |

The stand-alone tree of each of the first eight users holds no crate that names an item of a
group that the user itself does not name. The tree of `vanilla_falling_block` holds
`vanilla_block_place` and `vanilla_item_launch`. The tree of `vanilla_item_entity` holds
`vanilla_item_launch`. The trees of `engine_inventory_click` and `player_holders` hold
`engine_inventory_menu`. Each of these names S only. `vanilla_death`, `client_world` and
`inventory_client` hold `player_holders`, so they are not witnesses of S alone.

The placement script finds seven files with one namer in the crate. Five of them are in S:
`load_inventory`, `store`, `consume`, `merge_into` and `occupant`. Two have `commit.rs` as the
one namer: `request_check` and `slot_policy`. `commit.rs` takes `Option<&SlotPolicy>` as a
parameter.

### The loot chain has one reader

The facts of RFD 44 are true at `151dcb4f7`. Step 6 of RFD 40 is done (commit `8b37db707`).
The placement script finds no file with one reader that the step did not place.

- `server` is the one production reader. It names `LootContext` and `Tool` of
  `loot_condition`, and `KeyedSeed`, `LootScratch`, `LootTables` and `add_loot_tables` of
  `loot_table`, in one file: `vanilla_blocks.rs`. It bakes and it rolls.
- `examples/loot_validate` bakes the tables. RFD 26 accepts no example as a witness.
- `worldgen_structure_place` and `worldgen_template_place` name a loot table key only. They
  name no crate of the chain.

## Determination

The lead decided open questions 4, 5 and 6 for the maintainer on 2026-12-10. Section "Open
questions" gives each decision. Section "Proposal" holds the other decisions that the author
proposes. Open questions 1, 2 and 3 stay with the maintainer.

## Proposal

### `item/src/`: no cut

The line ends when the first model ends. A cut of `item` before that has no meaning: each part
of the first model is deleted, and the last part holds 5 entries.

1. **No placement and no cut in `item`.** Each file of the first model and of its helpers is
   deleted by a step of #1114 or RFD 30. A move of a file that a later step deletes is work
   with no result.
2. **Each surviving type moves to its owner before step 5 of #1114.** The table of section
   "`item` holds two models" names the owner. A move is a part of step 5 or a pull request
   before it. No move leaves a re-export in `item`.
3. **`item` keeps `definition/`, `dialog.rs`, `inventory.rs`, `item_hover_map.rs` and
   `lib.rs`.** That is 5 entries. The lines of `item/src/` and of `item/src/component/` go
   away in step 5 of #1114.
4. **The item of a hover event needs a type after step 8 of RFD 30.** `Template` of `stack.rs`
   and `ItemTemplate` of `item_component` both end. Open question 1 asks for the type.

The order is: step 11 of RFD 30 (the decoder of the predicate types ends), step 3 of #1114 (both
halves), step 4 of #1114, the moves of item 2, then step 5 of #1114.

### `engine_item`: a cut into four crates

The cut gives each of G, Q and C its crate. S keeps the name `engine_item`. The counts are
after the placement of step 1.

| Crate | Layer | Files | Entries |
|---|---|---|---|
| `engine_item` | 5 | the 32 files of S that stay after step 1, less the methods of G, Q and C | 33 |
| `engine_slot_gate` | 5 | the 7 files of G, `lib.rs`, `slot_gate_app_ext.rs` | 9 |
| `engine_item_request` | 5 | the 6 files of Q, `lib.rs`, `request_source_app_ext.rs` | 8 |
| `engine_item_commit` | 5 | the 8 files of C less `request_check` (it moves into `commit`), `lib.rs`, `commit_plugin.rs`, `request_commands_ext.rs` | 10 |

The design changes, each in the step of the crate that it serves:

- `ItemAppExt` keeps `register_item_component`. `SlotGateAppExt` holds `register_slot_gate`.
  `RequestSourceAppExt` holds `allocate_request_source`. `request_sources.rs` holds the one
  resource that the third trait reads, so determination 22 of RFD 14 may move the trait into
  it. The step decides by the rule and states the count.
- `HolderCommandsExt` keeps `give` and `load_inventory`. `RequestCommandsExt` holds `request`.
- `ItemPlugin` stops to register the request resources. `CommitPlugin` registers
  `RequestScratch`, `RequestDrop` and `RequestResult`. The commit has no system. A plugin that
  calls `.request(..)` adds `CommitPlugin` when the app does not hold it.
- `inventory_transaction` leaves the manifest of `engine_item`.

`engine_item_request` is small. Determination 24 of RFD 14 allows it: it is the shared
vocabulary of a request, and five production crates name it.

**The order of the cut and the placement.** Determination 9 of RFD 14 counts the files of one
crate. Today `commit.rs` is the one namer of `SlotPolicy`, so a placement before the cut moves
`slot_policy.rs` into `commit.rs`, and thus into C. Then `vanilla_item_entity`,
`engine_inventory_click` and `player_holders` hold C, because each names `SlotPolicy`. After the
cut, no file of `engine_slot_gate` names `SlotPolicy`, and the type keeps its file. Thus step 1
places only the five files of S, and `slot_policy.rs` and `request_check.rs` wait for the cut.
`request_check.rs` moves into `commit.rs` in step 2, because both are in C.

**The cost in visibility.** C writes slots through five items of S that are `pub(crate)` today
(section "`engine_item` is four groups"). The cut makes them `pub`. Three of them are then a way
to write a slot or a stack that does not pass the gates and the policy. `AGENTS.md` makes each `pub` item of layer 5
a commitment to users. RFD 44 refused its loot candidate for a cost of this type. Open question
6 gives the decision of the lead: the cost is accepted. G makes `SLOT_LIMIT` public. It is the
count limit of STK-CNT-001, a value of the specification, and it adds no write path.

Without C, no cut exists: C depends on G and Q, and G and Q depend on S. If C stays in
`engine_item`, then G and Q cannot leave it without a cycle. Open question 6 is closed, so
steps 2 to 4 can run after step 1.

**The pairs.** S is below G and Q. G and Q are siblings. C is above all three. Determination 15
of RFD 14 asks for a witness of each pair. One side of a pair is enough.

| | G | Q | C |
|---|---|---|---|
| S | `vanilla_falling_block` holds S and not G | `vanilla_swing` holds S and not Q | `vanilla_block_place` holds S and not C |
| G | | `vanilla_item_entity` holds G and not Q | `engine_inventory_click` holds G and not C |
| Q | | | `engine_inventory_click` holds Q and not C |

Each witness is measured: its names in the table of section "`engine_item` is four groups",
and its tree at `151dcb4f7`. After the cut the tree of each witness must show the same
result. `engine_inventory_menu` and `vanilla_item_launch` are second witnesses of S.

**The dependency test.** The stand-alone tree of each witness of S loses
`inventory_transaction`, unless another crate of its tree holds it. The cut step measures
this. The tree of `engine_inventory_menu` holds `inventory_transaction` through
`inventory_menu`, so that tree does not change.

**What the cut does not close.** S holds 33 entries after the cut. The line of `engine_item`
stays. Two other works change S:

- Step 7 of RFD 30 gives the typed views, and step 8 puts each value of the patch into bytes.
  RFD 30 states that the rows of `engine_item` become the typed views that a plugin registers,
  and that one component holds the patch. The row store of S is `row`, `row_mask`, `cells`,
  `column`, `item_columns`, `item_components`, `component_state`, `effective`, `removed`,
  `undecoded` and `stack_rows`: 11 files.
- Open question 1 of RFD 8 decides the form of a live stack: an ECS entity or a value in its
  holder. With a value, the stack entities of S end.

After both, the candidate line of S is the stack store against the slots.
`vanilla_falling_block` names only `ItemCommandsExt`, and `ItemCommandsExt` names only
`spawn_stack`, which names no slot file. Thus it is the candidate witness of the stack store
without the slots. The design of that cut needs the counts after RFD 30 step 8 and the answer
of RFD 8. A later RFD gives it.

### `loot_condition` and `loot_table`: the gates of the loot kernel

This RFD finds no cut with a witness. The measurement of RFD 44 is true at `151dcb4f7`: one
production crate reads the chain, and it bakes and rolls in one file. A witness is a production
crate. This RFD does not name a crate that does not exist.

The loot kernel RFD (step 8 of RFD 44) starts when these four works are merged:

1. **Step 7 of RFD 44.** It gives the first production reader that evaluates a condition. If
   the bake stays in `server` or in a load crate, `vanilla_command` holds the evaluation and
   not the bake. That is the witness of the candidate line "the evaluation without the bake".
2. **Step 11 of RFD 30.** It changes `tool.rs`, `enchanted_bonus.rs` and `condition_file.rs`
   of `loot_condition`, and `modifier.rs`, `set_attribute.rs`, `item_rules.rs`, `baker.rs` and
   `loot_table_file.rs` of `loot_table` (RFD 40, section "What waits for RFD 30").
3. **Step 4 of #1114.** It deletes `WorkStack` and adds `StackDraft` (RFD 8, step 5). Thus
   `work_stack.rs` leaves `loot_table`, and the roll part of RFD 44 holds 7 entries in place
   of 8.
4. **Step 5 of #1114.** `loot_table` names `ComponentPatch`, `BannerPatterns`, `CustomData`,
   `FireworkExplosion`, `EquipmentSlot` and the book types of `item` today. Each read moves to
   a view or to the owner of the type.

After the four works, the two parts of `loot_table` hold 7 and 11 entries, and each is below
the limit. The cut still needs a crate that rolls a table and does not bake it. No such crate
exists, and none of the four works makes one. Open question 4 gives the direction: the witness
is a crate outside `server` that rolls a table and does not bake it. That crate is
`vanilla_block_drops`.

`loot_condition` keeps the three-part candidate of RFD 44. Its second part holds 17 entries.
Step 11 of RFD 30 changes `enchanted_bonus.rs` of that part, and the count after it is not
known.

## Migration

Each step is one pull request and one implementer job. A step of the type `refactor` changes no
behaviour. No step leaves a re-export of a moved item. Each step updates `docs/crates.md`.

1. **Placement of S in `engine_item`.** Type `refactor`. It waits for nothing.
   - Candidates by the script: `load_inventory` into `holder_commands_ext`, `store` and
     `consume` into `stack_commands_ext`, `merge_into` into `give`, `occupant` into `slots`.
     Each has one file that names it. The step applies determinations 9, 17 and 22 of RFD 14
     to each candidate, and it moves only a file that the rules move.
   - `slot_policy.rs` and `request_check.rs` do not move in this step. Section "The order of
     the cut and the placement" gives the reason.
   - Entries: 59 to 54, at most.
   - Conflicts: each open change of `engine_item`.
2. **`engine_item_commit`.** Type `refactor`. After step 1.
   - Crates: `engine_item`, the new `engine_item_commit`, and each crate that calls
     `.request(..)` or adds `ItemPlugin` and commits: `client_gui`, `inventory_predict`,
     `inventory_server`, `inventory_server_sync`, `vanilla_inventory`, `server`, and the tests
     or benches of
     `vanilla_inventory_persistence`, `engine_inventory_click`, `player_holders` and
     `examples/inventory_minigame`.
   - Files: the 8 files of C; `request_check.rs` moves into `commit.rs`. `CommitPlugin` and
     `RequestCommandsExt` come from `item_plugin.rs` and `holder_commands_ext.rs`. The five
     items of S that C calls become `pub`, and so does `SlotAccess::OPEN` of G.
   - Entries: `engine_item` 54 to 46, at most; `engine_item_commit` 10.
   - Witness: the tree of `engine_inventory_click` holds `engine_item` and not
     `engine_item_commit`. The tree of `player_holders` shows the same.
   - Tests: `request.rs`, `request_check.rs`, `slot_policy.rs`, `allocations.rs`, `equipped.rs`
     and `slot_changed.rs` of `tests/it/` name a request. Each test that commits a request moves
     to `engine_item_commit`. No test is removed or made weaker.
   - Stop: an item of S other than the five that C needs as `pub`.
3. **`engine_slot_gate`.** Type `refactor`. After step 2.
   - Files: the 7 files of G. `SlotGateAppExt` comes from `item_app_ext.rs`. `SLOT_LIMIT`
     becomes `pub`.
   - Entries: `engine_item` 46 to 39, at most; `engine_slot_gate` 9.
   - Witness: the tree of `vanilla_falling_block` holds `engine_item` and not
     `engine_slot_gate`.
4. **`engine_item_request`.** Type `refactor`. After step 2. It can run beside step 3.
   - Files: the 6 files of Q. `RequestSourceAppExt` comes from `item_app_ext.rs`.
   - Entries: `engine_item` 39 to 33, at most, when step 3 is merged; `engine_item_request` 7
     or 8.
   - Witness: the tree of `vanilla_item_entity` holds `engine_slot_gate` and not
     `engine_item_request`. The tree of `vanilla_swing` holds neither.
5. **The owners of the surviving types of `item`.** Type `refactor`. After step 11 of RFD 30
   and steps 3 and 4 of #1114, or as a part of step 5 of #1114.
   - The moves of section "`item/src/`: no cut", item 2, for each type whose owner exists.
   - Open questions 2 and 3 gate the other types.
6. **The end of the first model.** Step 5 of #1114. It deletes `component/`, `kind.rs`,
   `patch.rs`, `stack.rs`, the four helpers and the test support of the first model. The
   pull request that moves the last hash vector deletes `hash_ops.rs` and `fixtures/`.
   - Entries: `item` 17 to 5. The lines of `item/src/` and `item/src/component/` go away.
7. **The loot kernel.** Step 8 of RFD 44, after the four works of section "`loot_condition`
   and `loot_table`: the gates of the loot kernel". Open question 4 gives its direction.
8. **The stack store of `engine_item`.** Its own RFD, after step 8 of RFD 30 and open question 1
   of RFD 8. Its first part is done: the stack entity holds `Kind`, `Count` and one `Patch`
   component, and no per-type ECS component remains. The 11 row files end with it. The form of a
   stack in a holder, entity or value, stays open.
9. **`engine_slots`.** Type `refactor`. It waits for nothing. `engine_item` holds 21 entries
   after the first part of step 8, and the line `wide-directory` stays.
   - Placement first: `Equipped` has one namer, `item_plugin.rs`, and moves into it. The
     one-namer rule does not move `ItemSet`: the plugin uses it only in a body.
   - Files: `slots`, `slot_ref`, `slot_changed`, `selected` and `in_slot`, with `lib.rs`. The
     crate has `bevy_ecs` only and holds the slot table, the position of a slot, the message of
     a change and the relation that fills a slot. `in_slot.rs` moves with them because its
     hooks are the only writer of `Slots`. The writer stays `pub(crate)` that way, and the
     table cannot lose its link to the stacks.
   - Visibility: `touch` and `InSlot::slot_ref` become `pub`. Production code of
     `engine_item` calls both.
   - Entries: `engine_item` 21 to 15; `engine_slots` 6. The line `wide-directory` of
     `engine_item` goes away.
   - Witness: the tree of `engine_inventory_menu` holds `engine_slots` and not
     `engine_item`. Before the step it held `engine_item`. `engine_inventory_menu` names only
     `Slots` and `SlotRef` in `src/`.
   - Directory: `crates/engine/player` holds 15 crates, and a sixteenth gives a finding. The
     four crates of the item chain and `engine_slots` move to `crates/engine/item`.
   - Not closed: `RegisterError` and `SLOT_LIMIT` have no reader in `engine_item`. Their
     readers are `engine_slot_gate` and `engine_item_request`, and those two still pay for
     `engine_item`. This step does not move them.

Step 1 is done. Steps 2 to 4 can run. Step 5 waits for step 11 of RFD
30 and steps 3 and 4 of #1114.
Step 6 waits for step 5. Steps 7 and 8 wait for the works that they name.

The checks of each step:

- `cargo nextest run -p <crate>` for each crate that the step touches;
- `deslop-please --lang rust --allow .deslop-please.allow` reports no new finding;
- the stand-alone tree of the witness that the step names;
- `ls <crate>/src | wc -l` gives at most 15 for each new crate;
- a search of `docs-site` and `docs/spec` for each moved file.

## Options not chosen

- **A cut of `item` into the first model and the definitions now.** The first model has no
  reader that takes it without the definitions, and its files are deleted later. A cut for a
  part that ends is work with no result.
- **One crate for G, Q and C.** It holds about 21 entries. `vanilla_item_entity` takes G without Q,
  so the three groups are not one abstraction.
- **G and Q in one crate.** G names no item of Q. `vanilla_item_entity` is a witness against it.
- **The cut of S by the stack store now.** The stack store holds 11 row files that step 8 of
  RFD 30 replaces, and RFD 8 can end the stack entities. A count before those works is not a
  design.
- **`server` divided into a bake crate and a roll crate, as a witness for `loot_table`.** No
  such crate exists, and RFD 26 refuses an invented witness. Open question 4 gives the
  direction: `vanilla_block_drops` rolls and does not bake.
- **A merge of the small request files.** RFD 26 refuses a merge for the count.

## Open questions

1. **The item of a hover event after step 8 of RFD 30.** `Text<Template>` is named in about 40
   crates. `Template` (first model) and `ItemTemplate` (`item_component`) both end. Which type
   holds the item of a hover event and the item body of a dialog: a view over the bytes of
   `item_stack`, or a type of `item_stack`?
   Closed. The lead decides one generic type `ItemValue<M>` in `item`. It holds the item of a
   hover event, the item body of a dialog, the item of a particle, the icon of an advancement
   and the item of a recipe display. Each mode of `Refs` has its own form:
   - Named: `SavedItem` holds the id, the count and the components as NBT. Its serde checks
     that the item is not air and that the count is in `1..=99`. It does not read the
     components, because that needs the names of the registries.
   - Resolved: a newtype over `ItemTemplate` of `item_stack`. `Resolve::resolve` reads the
     components through `read_saved_patch`, so the load checks each component value
     (REG-FLD-442). `Resolve::name` writes them through `write_saved`.
   - Wire: `WireTemplate` of `item_stack_wire` holds the bytes of a template in the order id,
     count, patch (STK-TPL-003). The packet decode scans the frame and keeps the bytes.
   The codecs of `item_stack_saved` and `item_stack_wire` need the name traits `NameIds` and `IdNames`. Thus `Resolver`
   gains `number_in` and `tag_number_in`, and `Namer` gains `name_in` and `tag_name_in`. Each
   takes the key of a registry and has no default body. Two private adapters in `item` give a
   `NameIds` over a `Resolver` and an `IdNames` over a `Namer`. The saved write takes both traits, so the
   `Namer` adapter also implements `NameIds` and holds no table for it. `ItemHoverMap` moves fields between
   `ItemHover` of `text` and `SavedItem` and needs no context.
2. **The owner of `SwingAnimationKind`.** RFD 30 puts `SwingKind` in `swing`, a rules crate.
   `protocol_clientbound` names the type in a packet field, and a data crate must not depend on
   a rules crate. Does the word come from the generated table of `item_shape`, or does the
   packet hold the wire id and `swing` give the meaning?
3. **The owners of `PaintingVariantValue`, `DyeColor`, `RgbInt`, `ArgbInt` and `GlobalPos`.**
   No crate of their domain exists. Determination 24 of RFD 14 refuses a crate for one helper.
   Which existing crate takes each? Partly closed. The lead gives `PaintingVariantValue` and
   `DyeColor` to `item`, each in a flat file, and `RgbInt` and `ArgbInt` to `codec`. The lead
   gives `GlobalPos` and `SwingAnimationKind` to `protocol_field`. That move waits for step 6:
   `LodestoneTracker` and `SwingAnimation` of `item` hold the two types, and `protocol_field`
   depends on `item`.
4. **The loot kernel.** Closed. The lead decided it for the maintainer, and it answers open
   question 1 of RFD 44. A crate outside `server` that rolls a table and does not bake it is
   accepted as the witness of both loot lines. That crate is `vanilla_block_drops`. The first
   text named a crate that bakes. A crate that bakes would hold the baker, and the witness of a
   cut must read only the part that the cut leaves below it. The bake call stays in `server`,
   and `server` passes the baked tables to `vanilla_block_drops` by value.
5. **The crate names of `engine_item`.** Closed. The lead accepted `engine_slot_gate`,
   `engine_item_request` and `engine_item_commit`.
6. **The slot writes of S as public items.** Closed. The lead decided it for the maintainer:
   the public slot writes for the commit crate are accepted. The five items stay in
   `engine_item`, the crate that owns the slots, and become `pub` there. They are the raw write
   layer of the slots, and a user can replace that layer. `engine_slot_gate` and
   `engine_item_request` are above it. `engine_item_commit` is above all three and calls the
   five items. The project allows no doc comment, so a name that writes a slot says "raw".
   Section "Status" gives each name.

Open points that the author did not measure:

- No build ran. The entries after each step are design counts.
- Determination 17 of RFD 14 counts only a parameter or a result. The script counted each
  name. Step 1 applies the rule.
- The count of `shallow-module` of each new crate.

## What would reopen this

- A production crate that rolls a loot table and does not bake it. Then `loot_table` gets its
  cut.
- A decision on the live stack (RFD 8, open question 1). Then step 8 gets its design.
- A file of S that names an item of G, Q or C after step 1. Then the groups are measured again.

## Objections

The review pass of RFD 1 did not run. No objection is recorded.

## References

- RFD 8: The item stack model. `docs/rfd/0008-item-stack-model.md`.
- RFD 14: The crate rule and the sub-group directories of a layer.
  `docs/rfd/0014-crate-rule-and-layer-groups.md`.
- RFD 26: The cut criteria for a crate that has no witness.
  `docs/rfd/0026-crate-cut-criteria.md`.
- RFD 30: Item components as shapes. `docs/rfd/0030-item-component-shapes.md`.
- RFD 37: The cut of the engine player and world crates.
  `docs/rfd/0037-engine-player-world-cut.md`.
- RFD 40: Cut the block simulation, the path search and the loot chain.
  `docs/rfd/0040-rules-cut.md`.
- RFD 44: The readers of the loot chain and the cut of the predicates.
  `docs/rfd/0044-loot-chain-readers.md`.
- Issue #1114: one item stack model. Issue #1108: one convention for a kernel that reads the
  world.

## Status

2026-12-10: first text. The author measured the facts at commit `151dcb4f7`. `engine_item`
gets a cut into four crates with measured witnesses. The cut waits for open question 6, and
the line stays on the slots and the stack entities after it. `item/src/` ends with the first item model and needs no cut. `loot_condition`
and `loot_table` get the gates of the loot kernel RFD and no cut. No determination of the
maintainer exists.

2026-12-10: open questions 4, 5 and 6 are closed. The lead decided them for the maintainer.
Steps 2 to 4 can run. Step 1 is done: `engine_item` goes from 59 to 54 entries. Open questions
1, 2 and 3 stay open. The hover event item type, the owner of `SwingAnimationKind` and the
owners of the other types of `item` wait for the maintainer.

2026-12-10: step 2 is done. `engine_item` goes from 54 to 46 entries, and
`engine_item_commit` holds 10. `request_check.rs` moved into `commit.rs`. The lead decided the
place of the raw slot writes, and open question 6 now states it. The crate order does not
change: S is lowest, G and Q are above S, and C is above all three. The names of the five items
follow one test: a name says "raw" when the item places a stack in a slot without the gates and
the policy.

- `Placement::apply` becomes `Placement::apply_raw`, and `InSlot::new` becomes
  `InSlot::new_raw`. Each places a stack without the gates.
- `capacity` and `Placement::of` keep their names. Each is a read.
- `write_slot_changed` keeps its name. It writes a message and changes no slot.
- `spawn_stack` keeps its name. It puts the stack in no slot, and `ItemCommandsExt::spawn_stack`
  is public already.
- C also reads `SlotAccess::OPEN` of G. It becomes `pub`. It is a value and adds no write path,
  as `SLOT_LIMIT` does in step 3. The lead has not decided this item yet.
- `inventory_server_sync` names `InventorySet`, so it is in the crate list of step 2.
- `InventoryPredictPlugin`, `InventoryServerPlugin` and `VanillaInventoryPlugin` call
  `.request(..)`. Each adds `CommitPlugin` when the app does not hold it. The lead has not
  confirmed this choice yet.
- The test of the full gate table reads only G, so it stays in `engine_item` as
  `tests/it/slot_gates.rs`. The request row of each of the tables of `equipped.rs` and
  `slot_changed.rs` is a test of its own in `engine_item_commit`.

2026-12-10: step 4 is done. `engine_item` goes from 46 to 40 entries, and
`engine_item_request` holds 7. Step 3 is not merged, so `engine_item` keeps
`inventory_transaction`, `Reason` and `Rejected` for G. `RequestSourceAppExt` comes from
`item_app_ext.rs`. Only `request_source_app_ext.rs` names `RequestSources`, so determination 9
of RFD 14 moves that resource into it, and `request_sources.rs` goes away.

- The lint `shallow-module` found the first form of the crate: it showed 9 of its 14
  functions, and `Request` showed 8. The limit is 7. The lead ruled that `split`, `merge`,
  `swap`, `drop` and `set` repeat the variants of `Op`, which `ops` already gives. One method
  `Request::with` takes an `Op` and replaces the five. The behaviour does not change.
- `RequestId` and `RequestKind` keep their files. Crates outside `engine_item_request` name
  them, so determination 9 does not apply.
- The stand-alone tree of `vanilla_item_entity` holds `engine_item` and not
  `engine_item_request`. The tree of `vanilla_swing` holds neither. The tree of
  `engine_inventory_click` holds `engine_item_request` and not `engine_item_commit`.
- The half of the witness that names `engine_slot_gate` waits for step 3.

2026-12-10: step 3 is done. `engine_item` goes from 40 to 33 entries, and `engine_slot_gate`
holds 9. `inventory_transaction` leaves the manifest of `engine_item`. `SlotGateAppExt` holds `register_slot_gate`, and `SLOT_LIMIT` is `pub`. The test of the
full gate table moved to `engine_slot_gate`. Each test of `slot_policy.rs` commits a request, so
it stays in `engine_item_commit`. The lead decided three items of step 2 and one item of the
crate map:

- `SlotAccess::OPEN` is `pub`. It is a value and adds no write path.
- `InventoryPredictPlugin`, `InventoryServerPlugin` and `VanillaInventoryPlugin` add
  `CommitPlugin` when the app does not hold it.
- `engine_item` re-exported `Reason` and `Rejected` of `inventory_transaction`. A crate does not
  re-export the items of another crate, so the re-export is removed. Each importer names
  `inventory_transaction`.
- The stand-alone tree of `vanilla_falling_block` holds `engine_item` and not
  `engine_slot_gate`. The tree of `vanilla_item_entity` holds `engine_slot_gate` and not
  `engine_item_request`. This completes the witness of step 4.
- `InventorySet` stays in `engine_item_commit`. `vanilla_inventory` configures both sets and adds
  systems in `Drops`, `inventory_server` adds systems in `Input`, and `inventory_server_sync`
  orders after `Drops`. No orderer is below the others, so the lead ruled: the set goes to the
  lowest crate that each orderer depends on directly. The three orderers depend directly on
  `engine_item_commit`.

2026-12-10: the witness of the cut of `loot_table` changes. The lead decided it for the
maintainer. Open question 4 named a crate that bakes the loot registries. The witness is now
`vanilla_block_drops`, a crate that rolls a table and does not bake it.

- `vanilla_block_drops` is in `crates/vanilla/world`. It holds `VanillaBlockDrops` and its
  `BlockDrops` implementation, which left `vanilla_blocks.rs` of `server`.
- `add_loot_rules` stays in `server`. It bakes `LootTables` and passes the tables, the item
  count and the blocks to `VanillaBlockDrops::new` by value.
- `crates/profiles.json` gets the row "Minigame server" for `vanilla_block_drops`. The row
  refuses every other `vanilla_*` crate.

2026-12-10: the cut of `loot_table` is done. The witness `vanilla_block_drops` makes the four
works of the section "Proposal" no condition of the cut.

- `loot_table` keeps its name and holds the roll: 8 files and `lib.rs`, 9 entries.
- `loot_table_bake` is a new crate in `crates/rules/inventory`. It holds the bake and the file
  form: 11 files and `lib.rs`, 12 entries. It depends on `loot_table`.
- `LootTables::bake` becomes the function `bake_loot_tables`, and `ItemRules::bake` becomes
  `bake_item_rules`. `LootTables` gets the constructor `LootTables::new`.
- The baker builds the nodes from outside their crate. The node types `Table`, `Pool`,
  `Entry`, `EntryKind`, `Span`, `Modifier`, `ModifierOp`, `CountIncrease`, `SetLevel`,
  `SetAttribute`, `ItemRules` and `EnchantmentRule` are public with public fields. A struct
  literal is their constructor.
- The tests that read JSON, bake it and roll it moved to `loot_table_bake`, which sees both
  crates. The tree of `vanilla_block_drops` holds `loot_table` and not `loot_table_bake`.
- The entry `wide-directory` of `loot_table` is removed from `.deslop-please.allow`.
  `deslop-please` reports no new finding.

2026-12-10: the cut of `loot_condition` has a design. The lead accepted it for the maintainer. It
replaces the part of RFD 44 that finds no cut. The witnesses are `vanilla_block_drops` and
`loot_table`. Each rolls or evaluates a condition and never bakes one.

- `loot_condition` keeps its name and holds the context, the nodes and the evaluation: 14 files
  and `lib.rs`, 15 entries. It has no file form and no baker.
- `loot_condition_bake` is a new crate in `crates/rules/inventory`. It holds the bake, and
  `loot_condition_file` of `crates/data` holds the file forms. It depends on `loot_condition`.
  The tests of `tests/it/` that read JSON, bake it and evaluate it move to it, because it sees
  both crates.
- The tree of `vanilla_block_drops` holds `loot_condition` and not `loot_condition_bake`. The
  tree of `loot_table` shows the same. `loot_table_bake` takes both crates. `loot_table` takes
  `loot_condition_bake` as a dev-dependency only, for one inline test.
- Placement runs first, on the 41 entries, and gives 30. Ruling R1 of the lead: placement
  of step 1 of RFD 26 runs on a crate that a cut creates. Determination 17 of RFD 14 forbids
  only a second pass on files that one pass made.
- The three node enums are public. `Test` becomes `Condition`, `IntNode` becomes `IntProvider`,
  and `FloatNode` becomes `FloatProvider`. Their variants and their fields are public. The three
  wrapper files end, and `IntProvider::constant(value)` becomes `IntProvider::Constant(value)`.
  This removes 3 entries and gives 27.
- The evaluator is public and is named `ConditionEvaluation`. A caller writes
  `ConditionEvaluation::new(inputs, random, scratch).test(&condition)`. The methods `read_int`
  and `read_float` read a provider. A node never names the evaluator. `Named<N>` becomes
  `NamedEntry<N>`.
- `EntryKind` ends. `MemberKind` replaces it in the baker and in the dependency record.
  `NamedEntries::reach` ends. The baker reads the public fields of `NamedEntries`, `NamedEntry`
  and `Reach`.
- The small types go to the file of their one namer, as determination 9 of RFD 14 says. The
  parts of the file forms go to `condition_file.rs`. `BakeReport` and `NamedSource` go to
  `condition_baker.rs`. `ScoreView` and `ScoreHolder` go to `loot_world.rs`. `ValueCheck`,
  `WeightedEntry`, `ScoreTarget`, `EnvironmentRead` and `EnvironmentNumber` go to `node.rs`.
  `equipment_slots` goes to `condition_baker.rs`.
- No spare entry exists. The lower crate holds 15 entries, and the upper crate holds 11.
- The four reasons of RFD 44 for the candidate have answers:
  - The second part holds 15 entries, not 17. Placement removes the small files, and the
    wrappers end.
  - The cut has two parts. The context, the nodes and the evaluation stay together, so no
    crate must build a context and not evaluate.
  - The crate that evaluates and does not bake exists. It is `loot_table`, and the end user
    is `vanilla_block_drops`.
  - The baker builds the nodes from outside, so the node types are public. Each public type
    is a node that a caller reads, and no constructor wraps a field. The lint counts of
    `shallow-module` follow this note when the step is done.
- The entry `wide-directory` of `loot_condition` is removed from `.deslop-please.allow`.
- The cut is done. `deslop-please` reports no finding on `loot_condition` (15 entries in
  `src/`) and none on `loot_condition_bake` (11 entries), so `shallow-module`,
  `field-leak`, `tangle` and `module-cycle` count zero on both. The second part holds 11
  entries, not 15, because `named_source` became `dependency` and `EntryKind` ended. The
  workspace baseline drops from 10 findings to 9.

2026-12-11: open question 1 is closed (section "Open questions"). Step 5 of #1114 adds the
type family `ItemValue<M>` in `item`, adds `WireTemplate` to `item_stack_wire` and the four
dynamic lookups to `Resolver` and `Namer`. Then it moves the surviving types to their owners and
deletes the first model. `item/src` holds 12 entries after the step, and the two lines of
`item` leave `.deslop-please.allow`.

2026-12-11: step 6 is done. The first model, its helpers and its test support are deleted.
`item/src` holds 13 entries: 12 plus `lib.rs`. The two lines of `item` leave
`.deslop-please.allow`. The vector `hash_ops.json` moves to the tests of `item_stack_hash`,
its only reader. The tests of `protocol_clientbound` read the stack model of `item_stack`.
