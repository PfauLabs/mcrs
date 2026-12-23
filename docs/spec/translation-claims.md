# Claims of a container click in a translated session: behavioural specification

Version: see `assets/minecraft/version.json`.

A client sends a claim for each slot that a container click changes, and a claim for the cursor.
The server compares each claim with its own stack, and sends a stack again when they do not match.
This document states one model of a claim for each translated session, from protocol 769 to
protocol 777. Each translation hop states only its own list in section 3, and cites this document.

## 0. Conventions

### 0.1 Terms

- **Server**, **client**, **down hop**, **up hop**, **join by key**, **substitute** and **counter**:
  as `translation-777.md`, section 0.1, defines them.
- **Native version**: 26.4, protocol 778. The server compares claims in the form of this version.
- **Hop**: the translation between two adjacent protocol versions. The **lower version** of a hop
  is the older one. The **upper version** is the newer one.
- **Claim**: a hashed stack of `item-stack.md`, STK-HSH-001, that a client sends in a container
  click. It has an item, a count, value entries and removal entries.
- **Persistent form**: the saved form of a component value. The hash of a component is the hash of
  its persistent form (`item-stack.md`, STK-HSH-004). Each version hashes its own persistent form.
- **Client stack**: the stack that the client of the session holds in a slot. Normally it is the
  result of each down hop of the stack of the server.
- **Never-matching claim**: a claim with a non-air item, the count 0, no value entry and no removal
  entry. The server never has a stack with the count 0 in a slot, so this claim never matches.
- **False match**: a claim matches the stack of the server, but the client stack is not the result
  of the down hops of that stack. The server then sends nothing, and the client keeps a wrong
  stack.
- **Unsafe type**: a component type that is unsafe at a hop, by the test of TRC-CLM-003.

### 0.2 Provenance and confidence

The labels of `registry.md`, section 0.3, apply. A rule with the label `design` states a
translation choice. The reference has no translation, so such a rule is never a deviation.

### 0.3 ID prefixes

| Prefix | Subject |
|--------|---------|
| `TRC-CLM` | the model of a claim |
| `TRC-HOP` | the list of each hop |
| `TRC-EXP` | the experiments |

### 0.4 Scope

In scope: the claims of `container_click` in each translated session, and the answer of the
server to them.

Out of scope: the form of a hashed stack (`item-stack.md`, section 6.7), the click itself
(`inventory-transactions.md`), and a full stack that a client in creative mode sends. Each hop
states the up hop of a full stack in its own rules.

---

## 1. The answer of the server

### TRC-CLM-001: What the server does with a claim

- **Observer:** the client of the session and a player.
- **Behavior:** the server runs each click on its own stacks. A claim never changes the result of
  the click.
- **Behavior:** after the click, the server compares each claim as `inventory-transactions.md`,
  ITX-JAV-004, states. A claim matches a stack as `item-stack.md`, STK-HSH-003, states.
- **Results:**
  - A slot claim that does not match gives one `container_set_slot` for that slot. The packet has
    the next state id.
  - A cursor claim that does not match gives one `set_cursor_item`.
  - A state id that is not the state id of the server gives one `container_set_content`, with each
    slot, the cursor and the next state id. Then the server sends no `container_set_slot` and no
    `set_cursor_item` for that click.
  - A claim for a slot that the menu does not have has no result.
  - A never-matching claim gives the result of a claim that does not match.
- **Session:** a claim never closes the session. An owner decision makes an untranslatable claim
  a never-matching claim, never a disconnect.
- **Repeated cost:** each click on a stack with a claim that does not match gives one more packet.
  The claim of the next click on the same stack is the same, so the cost repeats.

Provenance: `black_box_confirmed` for the results, by TRC-EXP-001, for pick-up clicks in the menu
of the player inventory. `source_suggested` for each other click mode and menu. Kind: semantic.
Confidence: high.

---

## 2. The model

### TRC-CLM-002: The up hop of a claim

- **Observer:** a player.
- **Behavior:** each up hop maps the item id of a claim by a join by key, from the lower version to
  the upper version. It maps the type id of each value entry and of each removal entry in the same
  way.
- **Behavior:** each up hop keeps each hash value and the count.
- **Behavior:** an empty claim stays empty. TRC-HOP-001 gives one exception, at 769 to 770.
- **Exceptions:** TRC-CLM-003 lists the claims that become a never-matching claim. A rename of a
  type with the same persistent form keeps the hash and changes only the type id (section 3).
- **Result:** for a claim that no hop changes into a never-matching claim, the server compares the
  hashes of the client version with the hashes of the native version.

Provenance: `design`. Reason: an up hop cannot see the value of a hash, so it can only keep the
hash or make the claim a never-matching claim. Kind: semantic. Confidence: high.

### TRC-CLM-003: When a claim becomes a never-matching claim

- **Observer:** a player.
- **Unsafe type:** a component type is unsafe at a hop when these two conditions are true:
  1. a value of the lower version and a value of the upper version have the same persistent form;
  2. the down hop of the hop changes the value of the upper version into another value.
- **Reason:** for an unsafe type, a kept hash can give a false match.
- **Behavior:** the up hop makes the claim a never-matching claim in each of these cases:
  1. the claim has a value entry of a type that is unsafe at this hop;
  2. the claim has a value entry or a removal entry of a type that the upper version does not
     have;
  3. the claim has an item, or a value entry, that the up hop cannot map for another reason.
- **Removal entry:** a removal entry has no value. Thus it never makes a claim unsafe.
- **Safe type:** each other type keeps its hash. A hash that differs gives the result of
  TRC-CLM-005.
- **Lower claim:** a never-matching claim from a lower hop stays a never-matching claim. The up hop
  maps only its item.

Provenance: `design`. Reason: a false match leaves a wrong stack on the client with no packet
that corrects it. A never-matching claim costs one packet. Kind: semantic. Confidence: medium.

### TRC-CLM-004: The form of a never-matching claim

- **Observer:** the server.
- **Behavior:** the item of a never-matching claim is the item of the claim, mapped by a join by
  key. When the item has no key in the upper version, the item is `minecraft:stone`.
- **Behavior:** the count is 0. The claim has no value entry and no removal entry.
- **Forbidden:** a hop never sends the item and the count of a claim with no entries in place of
  a claim that it cannot translate. Such a claim matches a stack of the server with no patch, and
  then a false match can occur.
- **Count:** each never-matching claim that a hop makes adds 1 to the counter `resynced`
  (`translation-777.md`, TR777-GEN-004). A never-matching claim from a lower hop adds nothing more.

Provenance: `design`. Reason: the server never holds a stack with the count 0, so only this claim
never matches. Kind: semantic. Confidence: high.

### TRC-CLM-005: A kept hash that differs

- **Observer:** a player.
- **Behavior:** a kept hash can differ from the hash of the server for the same stack. The server
  then sends the slot or the cursor again (TRC-CLM-001). This is the result of a never-matching
  claim, and it is correct.
- **Causes:** these are examples:
  - a type with a persistent form that differs between the versions, and no value of the lower
    version has the form of a value of the upper version;
  - a substitute item or a substitute value. The claim names the substitute, and the server
    stack names the source-only key;
  - a patch entry that the client keeps and the server does not keep, because the default values
    of an item differ between the versions;
  - a type of the upper version only, in the patch of the server stack.
- **Behavior:** the up hop changes none of these claims.

Provenance: `design`. Reason: a hash that differs never gives a false match, so the up hop needs no
record of the stacks. Kind: semantic. Confidence: medium.

### TRC-CLM-007: Order of the hops

- **Observer:** the server.
- **Behavior:** the up hops apply in order, from the version of the client to the native version.
  Each hop applies TRC-CLM-002 and TRC-CLM-003 with its own list of section 3.
- **Behavior:** a hop never puts back a hash or an entry that a lower hop removed.
- **Result:** a claim reaches the server with the hashes of the client version, or as a
  never-matching claim.

Provenance: `design`. Reason: each hop is safe on its own, so the chain is safe. Kind: semantic.
Confidence: medium.

---

## 3. The list of each hop

### TRC-HOP-001: Unsafe types and types with no upper form

- **Observer:** a player.
- **Behavior:** this table lists, for each hop, the cases of TRC-CLM-003. Each hop document states
  the down hop that makes a type unsafe.

| Hop | Rule of the hop | Never-matching claim when the claim has |
|-----|-----------------|-----------------------------------------|
| 769 to 770 | TR769-SB-002 | an added component or a removed component; the cursor after such a claim, in the same menu, until the menu closes |
| 770 to 771 | TR770-SB-004 | an item or a type that the up hop cannot map |
| 772 to 773 | TR772-SB-004 | an item or a type that the up hop cannot map |
| 773 to 774 | TR773-SB-003 | an item or a type that the up hop cannot map |
| 774 to 775 | TR774-SB-004 | an item or a type that the up hop cannot map |
| 775 to 776 | TR775-SB-003 | an item or a type that the up hop cannot map |
| 776 to 777 | TR776-SB-006 | `minecraft:map_color`; a value of `minecraft:trim`, `minecraft:instrument`, `minecraft:block_entity_data`, `minecraft:entity_data` or `minecraft:bucket_entity_data` |
| 777 to 778 | TR777-SB-003 | a value of `minecraft:consumable` or `minecraft:equippable` |

- **769 to 770:** a 1.21.4 client sends full stacks and no hash, so the up hop makes each claim. A
  stack with no patch gives a claim with no entries. Such a claim matches only a stack with no patch,
  so it is no false match. An empty cursor after a never-matching claim also gives a never-matching
  claim, which is an exception to TRC-CLM-002.
- **777 to 778:** in 26.3, an absent sound of a consumable means the default sound of eating. An
  absent equip sound or shearing sound means the default sound. In 26.4, an absent sound means no
  sound. The down hop writes `minecraft:intentionally_empty` for an absent sound of 26.4. Thus a
  26.3 value with an absent sound has the persistent form of a 26.4 value that the down hop
  changes.
- **776 to 777:** `minecraft:map_color` has no type in 26.3. A direct trim material and a direct
  instrument change in the down hop (TR776-SUB-009). TRC-Q-01 asks whether these two types are
  safe. Each NBT compound is a value of `minecraft:block_entity_data`,
  `minecraft:entity_data` and `minecraft:bucket_entity_data` in both versions, and the down hop
  changes some compounds (TR776-CHK-002, TR776-SUB-012).
- **Renamed type:** at 776 to 777, `minecraft:swing_animation` becomes
  `minecraft:attack_animation`. The persistent form of the value is equal, so the hash stays.
- **Safe types with forms that differ:** these types keep the hash. The hash can differ, with the
  result of TRC-CLM-005:
  - 770 to 771: a modifier with a display that is not the default, an equippable value with a
    shearing field that is not the default, and each text with a click event that opens a dialog or
    sends an id. No 770 value has such a field.
  - 772 to 773: `minecraft:profile` with a skin patch, and each text with object content.
  - 773 to 774: the animation of `minecraft:consumable`. The down hop writes the name `spear` of
    773 for each 774 value with the name `spear`, so the equal form has the same meaning on the
    client. `minecraft:can_place_on` and `minecraft:can_break` lose a check of any value of a
    component (TR773-ITEM-001). 773 has no value with such a check.
  - 774 to 775: a nested stack, or the item of a hover event, with the count 1. 26.1 never writes
    the count 1 in the persistent form, so no 26.1 value has the 1.21.11 form with the count 1.
  - 776 to 777: `minecraft:pot_decorations` is a list in 26.2 and an object in 26.3. The consume
    effect `minecraft:teleport_randomly` loses only a Boolean in the down hop.

Provenance: `design` for the choice, `source_suggested` for the persistent forms. Reason: each row
applies the test of TRC-CLM-003 to the down hop of that hop. Kind: semantic. Confidence: medium.

---

## 4. Experiments

### TRC-EXP-001: Claims against a server of 26.4

1. Start a vanilla 26.4 server with `tools/vanilla-server`. Join with a client of protocol 778.
2. Put a stack in slot 36 of the player inventory, and stone in slot 37. Use five stacks: a plain
   stack, a stack with two value entries, a consumable, a bundle with nested stacks, and a stack
   with two removal entries.
3. Send one pick-up click on slot 36 for each set of claims: correct claims; a wrong hash in the
   cursor claim; a never-matching claim for the cursor, for slot 36, and for both; a claim for slot
   200; a stale state id; an empty cursor claim; an empty claim for slot 37.
4. After each click, send a click with a stale state id, and read the full content.

Result: each case gives the packets of TRC-CLM-001, for each of the five stacks. The server closes
no session. The full content shows the result of the vanilla click in each case.

---

## 5. Degradations

| Result | Rule |
|--------|------|
| a click on some stacks makes the server send the slot or the cursor again | TRC-CLM-003, TRC-CLM-005 |

## 6. Intentional deviations

None.

## 7. Unresolved

- **TRC-Q-01: Trim and instrument at 776 to 777** (TRC-HOP-001). Apply the test of TRC-CLM-003 to
  each direct trim material and each direct instrument of the down hop of TR776-SUB-009. When no
  26.2 value has the form of a 26.3 value that the down hop changes, the two types are safe.
- **TRC-Q-02: Other clicks** (TRC-CLM-001). Repeat TRC-EXP-001 with the click modes quick move,
  swap, throw, clone and drag, with a menu other than the player inventory, and with a second click
  on the same stack before the answer.
