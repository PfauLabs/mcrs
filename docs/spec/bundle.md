# Bundles

Version: see `assets/minecraft/version.json`.

This document states the weight of the contents of a bundle and the items that can go into a
bundle. It also states a write into the entries of `minecraft:bundle_contents` through a slot
source. It does not prescribe an architecture.

## 0. Conventions

- **Bundle contents**: the value of the component `minecraft:bundle_contents` (`item-stack.md`,
  STK-SHP-051). It is a list of stacks that are not empty. Each stack of the list is an
  **entry**.
- **Weight**: a rational number in lowest terms, with no rounding. A weight can be **out of
  range** (BND-WGT-004).
- **Same item and components**: as `item-stack.md`, STK-EQ-001, states it. **Can stack**: as
  STK-EQ-003 states it.
- **Write**, **accept**, **refuse**, **selected slot**, **changed slot**: as `command-item.md`,
  section 0, defines them.
- **Sequence of stacks**: the stacks that a mode of `command-item.md`, CMD-ITEM-016, gives, in
  order. For the mode `modify` (CMD-ITEM-017), the sequence has one stack for each selected
  entry: the result of the modifier on a copy of that entry.
- Provenance labels: `registry.md`, section 0.3. Kinds: `README.md`, section "Semantics, not
  accidents". ID prefix: `BND`. The experiments are in section 4.
- The trace `tools/mcrs_minecraft_probe/traces/item_effects.json` is the record of experiment
  BND-E1. A step name in a provenance line names a step of that trace.

## 1. Scope

This document states the weight, the items that fit, and the writes of a slot source `contents`
(`loot.md`, LOOT-EVL-013). These are out of scope:

- the insert of a stack into a bundle by a loot function (`loot-functions.md`, item U6);
- the use of a bundle by a player in a menu, and the selected entry;
- the conditions of strict validation other than the weight (`item-stack.md`, STK-VAL-001).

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

- **Behavior:** a stack **fits in a bundle** when all of these are true:
  - it is not empty;
  - its item is not `shulker_box` or one of the 16 coloured shulker boxes;
  - its weight of one item is not out of range (BND-WGT-004).
- **Edge cases:** a bundle fits in a bundle.

Provenance: `source_suggested_black_box_confirmed` (BND-E1: `bundle-shulker`,
`bundle-fill-bundle`). Kind: semantic. Confidence: high.

### BND-WGT-004: A weight out of range

- **Behavior:**
  1. The weights of BND-WGT-001 and BND-WGT-002 are calculated in this order. For each entry, in
     the order of the entries: the weight of one item, then that weight times the count, then
     the sum of the earlier entries plus that product.
  2. Each result of step 1 is in lowest terms. When its numerator or its denominator is larger
     than 2147483647, the weight is out of range.
  3. A weight that needs a weight out of range is out of range. Thus a bundle with contents out
     of range has a weight of one item out of range.
- **Postconditions:**
  - Strict validation (`item-stack.md`, STK-VAL-001) rejects a stack whose bundle contents have
    a weight out of range. It does not reject contents that weigh more than 1.
  - The weight of an item of the vanilla data pack is never out of range. A patch of
    `minecraft:max_stack_size` can make it out of range.
- **Edge cases:** the entries 1 stone with each of the maximum stack sizes 97, 89, 83, 79 and 73
  have the sum of the weights with the denominator 97 × 89 × 83 × 79 × 73, which is larger than
  2147483647. The weight of these contents is out of range. Without the entry for 73, the weight
  is in range.

Provenance: `source_suggested_black_box_confirmed` (BND-E1: `bundle-out-of-range-strict`).
`source_suggested` for the order of step 1. Kind: semantic. Confidence: medium.

---

## 3. Writes through a slot source

### BND-SLT-001: A write into the entries of bundle contents

- **Inputs:** a stack, the selected entries of its bundle contents, a mode of `command-item.md`,
  and a sequence of stacks.
- **Behavior:**
  1. Start from the entries of the bundle contents of the stack, in order. A stack without the
     component has no entry. **Total** is the weight of the entries (BND-WGT-002). When total
     is out of range (BND-WGT-004), each write is refused, and steps 2 to 4 do not apply
     (BND-DEV-001).
  2. For each selected entry, in order, take the next stack of the sequence. Stop when the
     sequence has no more stack.
     - The empty stack is accepted. The entry becomes empty.
     - A stack that is not empty is accepted when it fits in a bundle (BND-WGT-003), and
       `total − old + new` is not larger than 1. Here `old` is the weight of the entry, and
       `new` is the count of the stack times the weight of one of its items. When
       `total − old + new` is out of range, the run has an **overflow** (BND-SLT-003).
     - An accepted write replaces the entry, and total becomes `total − old + new`. A refused
       write keeps the entry, and it still uses its stack.
  3. Only for `replace`, `fill` and `override`: when the entries end, and the sequence has more
     stacks, add new entries while total is less than 1. Each attempt to add an entry is a
     selected slot. For each attempt:
     1. Skip each empty stack of the sequence. A skipped stack is used. When the rest of the
        sequence has no stack that is not empty, stop.
     2. When the next stack fits in a bundle, and total plus its weight is not larger than 1, add
        it as a new entry. The new entry is a changed slot. Add its weight to total. When total
        plus its weight is out of range, the run has an overflow (BND-SLT-003).
     3. Else stop. The stack is not used.
  4. When at least one write was accepted, normalize the entries (BND-SLT-002).
  5. When at least one write was accepted, the new value of the component is the list of
     entries. When no write was accepted, the component keeps its value, and a stack without the
     component does not get it (`command-item.md`, CMD-ITEM-DEV-004).
- **Postconditions:**
  - A new entry has no limit of number. Only the weight limits it.
  - When no write is accepted, and the sequence is not empty, the command `item` fails as
    `command-item.md`, CMD-ITEM-019, states for a run with no changed slot. The run has a
    selected slot, so the error is not `commands.item.target.no_such_slot`. Example: `replace`
    with `shulker_box` gives `commands.item.target.failed.known_item`.
  - When no write is accepted, the stack keeps its components (`command-item.md`,
    CMD-ITEM-DEV-004).
- **Edge cases:**
  - A chest has, in `container.0`, a bundle with the five entries of the edge case of
    BND-WGT-004. A `replace` with `dirt` into the entries of `container.0` changes no slot. The
    command fails, and the bundle keeps its five entries.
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
     one exists, and the sum of the two counts is not larger than 99, that later entry gets the
     sum, and the entry is removed. When the sum is larger than 99, the two entries stay
     (BND-DEV-002).
- **Postconditions:** each entry has a count in the range of an item template, `1..99`
  (`item-stack.md`, STK-CNT-001).
- **Edge cases:**
  - `modify` with `set_count` 1 on the entries `[stone, dirt, stone]` gives `[dirt, 2 stone]`.
    A refused write on the same entries keeps `[stone, dirt, stone]`.
  - Saved contents can weigh more than 1. A `replace` with `air` into the first entry of
    `[dirt, 40 stone, 40 stone]` gives `[80 stone]`. The same write into
    `[dirt, 64 stone, 64 stone]` gives `[64 stone, 64 stone]`, because 128 is larger than 99.

Provenance: `source_suggested_black_box_confirmed` (BND-E1: `bundle-fill-stone`,
`bundle-modify-merge`, `bundle-refused-keeps-order`, `bundle-merge-in-limit`). The limit 99 is
`design` (BND-DEV-002). Kind: semantic. Confidence: high.

### BND-SLT-003: An overflow during a write

- **Behavior:** an overflow of BND-SLT-001, step 2 or step 3.2, stops the run of the command. The
  command fails with `command.failed` (`commands-packet.md`, CMDP-EXEC-005).
- **Postconditions:**
  - The stack of the overflow keeps its bundle contents. No write into that stack stays.
  - The writes of the same run into other stacks and other targets, before the overflow, stay.
  - The command sends no success message.
- **Edge cases:** a chest has, in `container.0`, a bundle with 1 stone of each of the maximum
  stack sizes 97, 89, 83 and 79. A second chest has the same four stones in `container.0` to
  `container.3`, and 1 stone with the maximum stack size 73 in `container.4`. A `replace` from
  `container.*` of the second chest into the entries of `container.0` of the first chest
  accepts the four writes of step 2. The addition of the fifth stone has an overflow. The
  bundle keeps its four entries.

Provenance: `source_suggested_black_box_confirmed` (BND-E1: `bundle-out-of-range-total`).
`source_suggested` for the writes into other stacks and other targets. Kind: semantic.
Confidence: medium.

---

## 4. Experiments

Each experiment runs on the vanilla dedicated server of the game version of this document, in
offline mode.

| Id | Steps | Observed result | Rules |
|----|-------|-----------------|-------|
| BND-E1 | Run the probe scenario `tools/mcrs_minecraft_probe/scenarios/item_effects.json`. The console steps `bundle-*` put bundles with known entries into the hotbar of a player, write into their entries with the command `item`, and read the slot with `data get entity`. The steps `bundle-out-of-range-*` give a bundle whose contents have a weight out of range to a player and to a chest, write into its entries, and read the chest with `data get block`. | The trace `tools/mcrs_minecraft_probe/traces/item_effects.json` has the reply of each write and the entries after it. | BND-WGT-001 to BND-WGT-004, BND-SLT-001 to BND-SLT-003, BND-DEV-001, BND-DEV-002 |

---

## Intentional deviations

### BND-DEV-001: A write into contents with a weight out of range

- **Rule**: BND-SLT-001, step 1.
- **Reference**: when the weight of the old contents is out of range, a write starts from no
  entry. The old entries are lost, and the written stacks become the new entries.
- **Reason**: parity is harmful, because an overflow defect of the reference destroys the
  entries of a player's bundle.
- **Visible to the client**: yes, in the stack of the slot and in the reply of the command.
- **Bug reference**: none.
- **Test**: a differential test does not compare the step `bundle-out-of-range-write` of BND-E1.

### BND-DEV-002: A merge above the count limit of an item template

- **Rule**: BND-SLT-002, step 2.
- **Reference**: the normalization merges two entries with no limit on the sum. Thus the
  entries `[dirt, 64 stone, 64 stone]` give one entry of 128 stone after a `replace` with `air`
  into the first entry. An entry of 128 has no saved form, so the bundle is lost: after the
  write, `data get block` finds no element at the slot of the bundle.
- **Reason**: parity is harmful, because the defect destroys a bundle and its entries.
- **Visible to the client**: yes, in the stack of the slot.
- **Bug reference**: none.
- **Test**: a differential test does not compare the step `bundle-merge-over-limit` of BND-E1.

## Unresolved

None.
