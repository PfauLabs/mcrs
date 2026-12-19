# Bundles

Version: see `assets/minecraft/version.json`.

This document states the weight of the contents of a bundle and the items that can go into a
bundle. It also states a write into the entries of `minecraft:bundle_contents` through a slot
source. It does not prescribe an architecture.

## 0. Conventions

- **Bundle contents**: the value of the component `minecraft:bundle_contents` (`item-stack.md`,
  STK-SHP-051). It is a list of stacks that are not empty. Each stack of the list is an
  **entry**.
- **Weight**: an exact rational number. A weight has no rounding.
- **Same item and components**: as `item-stack.md`, STK-EQ-001, states it. **Can stack**: as
  STK-EQ-003 states it.
- **Write**, **accept**, **refuse**, **selected slot**, **changed slot**: as `command-item.md`,
  section 0, defines them.
- **Sequence of stacks**: the stacks that a mode of `command-item.md`, CMD-ITEM-016, gives, in
  order.
- Provenance labels: `registry.md`, section 0.3. Kinds: `README.md`, section "Semantics, not
  accidents". ID prefix: `BND`. The experiments are in section 4.
- The trace `tools/mcrs_minecraft_probe/traces/item_effects.json` is the record of experiment
  BND-E1. A step name in a provenance line names a step of that trace.

## 1. Scope

This document states the weight, the items that fit, and the writes of a slot source `contents`
(`loot.md`, LOOT-EVL-013). These are out of scope:

- the insert of a stack into a bundle by a loot function (`loot-functions.md`, item U6);
- the use of a bundle by a player in a menu, and the selected entry;
- the check of strict validation (`item-stack.md`, STK-VAL-001).

---

## 2. Weight

### BND-WGT-001: The weight of one item

- **Behavior:** the weight of one item of a stack is the first of these that applies:
  1. The stack has the component `minecraft:bundle_contents`: the weight of its contents
     (BND-WGT-002), plus 1/16.
  2. The stack has the component `minecraft:bees` with at least one bee: 1.
  3. Else: 1 divided by the maximum stack size of the stack (`item-stack.md`).
- **Edge cases:** one stone weighs 1/64. One `ender_pearl` weighs 1/16. One empty bundle weighs
  1/16. One `bee_nest` with one bee weighs 1.

Provenance: `source_suggested_black_box_confirmed` (BND-E1: `bundle-fill-stone`,
`bundle-fill-pearl`, `bundle-fill-bundle`, `bundle-fill-bees`). Kind: semantic. Confidence: high.

### BND-WGT-002: The weight of bundle contents

- **Behavior:** the weight of bundle contents is the sum, over the entries, of the count of the
  entry times the weight of one item of the entry (BND-WGT-001).
- **Postconditions:**
  - A write of BND-SLT-001 never makes contents with a weight of 1 or less heavier than 1.
  - Saved contents can weigh more than 1. A write of the empty stack into an entry of such
    contents is accepted, and the weight can stay larger than 1.

Provenance: `source_suggested_black_box_confirmed` (BND-E1: `bundle-*`). Kind: semantic.
Confidence: high.

### BND-WGT-003: The items that fit in a bundle

- **Behavior:** a stack **fits in a bundle** when it is not empty, and its item is not
  `shulker_box` or one of the 16 coloured shulker boxes.
- **Edge cases:** a bundle fits in a bundle.

Provenance: `source_suggested_black_box_confirmed` (BND-E1: `bundle-shulker`,
`bundle-fill-bundle`). Kind: semantic. Confidence: high.

---

## 3. Writes through a slot source

### BND-SLT-001: A write into the entries of bundle contents

- **Inputs:** a stack, the selected entries of its bundle contents, and a sequence of stacks.
- **Behavior:**
  1. Start from the entries of the bundle contents of the stack, in order. A stack without the
     component has no entry. **Total** is the weight of the entries (BND-WGT-002).
  2. For each selected entry, in order, take the next stack of the sequence. Stop when the
     sequence has no more stack.
     - The empty stack is accepted. The entry becomes empty.
     - A stack that is not empty is accepted when it fits in a bundle (BND-WGT-003), and
       `total − old + new` is not larger than 1. Here `old` is the weight of the entry, and `new`
       is the count of the stack times the weight of one of its items.
     - An accepted write replaces the entry, and total becomes `total − old + new`. A refused
       write keeps the entry, and it still uses its stack.
  3. When the entries end, and the sequence has more stacks, add new entries while total is
     less than 1. Each attempt to add an entry is a selected slot. For each attempt:
     1. Skip each empty stack of the sequence. A skipped stack is used. When the rest of the
        sequence has no stack that is not empty, stop.
     2. When the next stack fits in a bundle, and total plus its weight is not larger than 1, add
        it as a new entry. The new entry is a changed slot. Add its weight to total.
     3. Else stop. The stack is not used.
  4. When at least one write was accepted, normalize the entries (BND-SLT-002).
  5. The new value of the component is the list of entries.
- **Postconditions:**
  - A new entry has no limit of number. Only the weight limits it.
  - When no write is accepted, and the sequence is not empty, the command `item` fails as
    `command-item.md`, CMD-ITEM-019, states for a run with no changed slot. The run has a
    selected slot, so the error is not `commands.item.target.no_such_slot`. Example: `replace`
    with `shulker_box` gives `commands.item.target.failed.known_item`.
  - When no write is accepted, the stack keeps its components (`command-item.md`,
    CMD-ITEM-DEV-004).
- **Edge cases:**
  - `fill` with stone on an empty bundle adds 64 entries of 1 stone. The normalization gives
    one entry of 64 stone. The command changes 64 slots.
  - `replace` with `shulker_box` on an empty bundle changes no slot.
  - A bundle with 1 stone and 15 `ender_pearl` (total 61/64): `replace` and `fill` with
    `diamond_sword` change no slot. `fill` with `ender_pearl` accepts both entries and adds 14
    entries, so it changes 16 slots. The result is one entry of 16 `ender_pearl`.
  - `fill` with `bundle` on an empty bundle adds 16 entries. A bundle cannot stack, so 16 entries
    stay.
  - `fill` with a `bee_nest` with one bee adds 1 entry.
  - `replace` from the slots `container.*` of a chest with the empty stack in `container.0` and
    stone in `container.1` adds one entry of stone.

Provenance: `source_suggested_black_box_confirmed` (BND-E1: `bundle-*`). Kind: semantic.
Confidence: high.

### BND-SLT-002: Normalization

- **Behavior:** go through the entries in order. For each entry:
  1. Remove an empty entry.
  2. When the entry can stack, find the first later entry with the same item and components. When
     one exists, that later entry gets the sum of the two counts, and the entry is removed.
- **Edge cases:** `modify` with `set_count` 1 on the entries `[stone, dirt, stone]` gives
  `[dirt, 2 stone]`. A refused write on the same entries keeps `[stone, dirt, stone]`.

Provenance: `source_suggested_black_box_confirmed` (BND-E1: `bundle-fill-stone`,
`bundle-modify-merge`, `bundle-refused-keeps-order`). Kind: semantic. Confidence: high.

---

## 4. Experiments

Each experiment runs on the vanilla dedicated server of the game version of this document, in
offline mode.

| Id | Steps | Observed result | Rules |
|----|-------|-----------------|-------|
| BND-E1 | Run the probe scenario `tools/mcrs_minecraft_probe/scenarios/item_effects.json`. The console steps `bundle-*` put bundles with known entries into the hotbar of a player, write into their entries with the command `item`, and read the slot with `data get entity`. | The trace `tools/mcrs_minecraft_probe/traces/item_effects.json` has the reply of each write and the entries after it. | BND-WGT-001 to BND-WGT-003, BND-SLT-001, BND-SLT-002 |

---

## Intentional deviations

None.

## Unresolved

None.
