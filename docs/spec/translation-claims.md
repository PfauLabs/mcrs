# Claims of a container click in a translated session: behavioural specification

Version: see `assets/minecraft/version.json`.

A client sends a claim for each slot that a container click changes, and a claim for the cursor.
The server compares each claim with its own stack, and sends a stack again when they do not match.
This document states one model of a claim for each translated session, from protocol 769 to
protocol 777. Each hop document states only the unsafe values of its own hop, and cites this
document.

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
- **Change of a name** and **change of a form**: the two kinds of a change that a down hop makes
  in a persistent form (TRC-CLM-008).
- **False match**: a claim that matches the stack of the server for a wrong client stack. The client
  stack differs from the result of the down hops in more than a change of a name. The server then
  sends nothing, and the client keeps the wrong stack.
- **Unsafe value** and **unsafe type**: a component value and a component type that are unsafe at a
  hop, by TRC-CLM-003.

### 0.2 Provenance and confidence

The labels of `registry.md`, section 0.3, apply. A rule with the label `design` states a
translation choice. The reference has no translation, so such a rule is never a deviation.

### 0.3 ID prefixes

| Prefix | Subject |
|--------|---------|
| `TRC-CLM` | the model of a claim |
| `TRC-HOP` | the rule of each hop |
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
  type with the same persistent form keeps the hash and changes only the type id. The hop document
  names the type.
- **Result:** for a claim that no hop changes into a never-matching claim, the server compares the
  hashes of the client version with the hashes of the native version.

Provenance: `design`. Reason: an up hop cannot see the value of a hash, so it can only keep the
hash or make the claim a never-matching claim. Kind: semantic. Confidence: high.

### TRC-CLM-003: When a claim becomes a never-matching claim

- **Observer:** a player.
- **Unsafe value:** a component value of the upper version is unsafe at a hop when these two
  conditions are true:
  1. the lower version has a value of the same type with the same persistent form;
  2. the down hop makes a change of a form in the value (TRC-CLM-008).
- **Unsafe type:** a component type is unsafe at a hop when it can have an unsafe value. It is also
  unsafe when a value of the type can hold an unsafe value inside it (TRC-CLM-009).
- **Reason:** for an unsafe type, a kept hash can give a false match. The hash shows only the
  form, and the form has one meaning in the server and another meaning in the client.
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
  - a change of a name (TRC-CLM-008). For a substitute, the claim names the substitute, and the
    server stack names the source-only key;
  - a patch entry that the client keeps and the server does not keep, because the default values
    of an item differ between the versions;
  - a type of the upper version only, in the patch of the server stack.
- **Behavior:** the up hop changes none of these claims.

Provenance: `design`. Reason: a hash that differs never gives a false match, so the up hop needs no
record of the stacks. Kind: semantic. Confidence: medium.

### TRC-CLM-007: Order of the hops

- **Observer:** the server.
- **Behavior:** the up hops apply in order, from the version of the client to the native version.
  Each hop applies TRC-CLM-002 and TRC-CLM-003 with the unsafe values of its own document.
- **Behavior:** a hop never puts back a hash or an entry that a lower hop removed.
- **Result:** a claim reaches the server with the hashes of the client version, or as a
  never-matching claim.

Provenance: `design`. Reason: each hop is safe on its own, so the chain is safe. Kind: semantic.
Confidence: medium.

### TRC-CLM-008: Change of a name and change of a form

- **Observer:** a player.
- **Change of a name:** a change of one of these kinds:
  - the down hop replaces a name that the lower version does not have. It writes a substitute, the
    lower name of the same object or the direct form of a sound;
  - the down hop removes a value or an entry with such a name (`translation-nbt.md`, TRN-NBT-003),
    or a value that is not valid (TRN-NBT-004).
- **Change of a form:** each other change of the persistent form. The lower version gives the form
  of the upper version another meaning, or it does not read that form. Examples:
  - an absent field that means a default sound in one version and no sound in the other version;
  - a block state with other field names.
- **Safe change:** a change of a name never makes a value unsafe. This applies to each type at each
  hop. Thus it applies in the same way to `minecraft:entity_data`, `minecraft:block_entity_data` and
  `minecraft:bees`.
- **Result of a change of a name:** the client normally holds the substitute, so its hash differs.
  The server sends the slot again (TRC-CLM-005).
- **Accepted result:** the claim and the server stack can have the same source-only name in NBT.
  This occurs only when the client made that NBT itself, for example in creative mode. The server
  then does not send the slot again, and the client keeps the source-only name in place of the
  substitute. The client and the server hold the same value, so this is not a false match.

Provenance: `design`. Reason: an owner decision accepts a resend that does not occur because of a
substitute. Kind: semantic. Confidence: high.

### TRC-CLM-009: Unsafe value inside another value

- **Observer:** a player.
- **Behavior:** the hash of a component includes each value inside it (`item-stack.md`,
  STK-HSH-004), and an up hop cannot see these values. Thus, when a hop has an unsafe value, each
  type of this list is also unsafe at that hop:
  1. **Stacks:** each type that holds item templates. These types have `yes` in the column
     "Stacks" of `item-stack.md`, STK-TYP-004. Examples are `minecraft:container`,
     `minecraft:bundle_contents`, `minecraft:charged_projectiles` and `minecraft:use_remainder`.
  2. **Exact components of a test:** `minecraft:lock`, `minecraft:can_break` and
     `minecraft:can_place_on`.
  3. **NBT with stacks:** `minecraft:entity_data`, `minecraft:block_entity_data` and
     `minecraft:bees`, at each hop that maps their NBT by value (`translation-nbt.md`,
     TRN-HOP-001).
- **Two forms:** a type of the list stays safe when condition 1 of TRC-CLM-003 is false for each
  of its values. The hop document names each such type.
- **Depth:** the list applies at each depth. An example is a bundle in a container.
- **Each value entry:** each value entry of such a type gives a never-matching claim, also when
  the value holds no unsafe value. A stack with no patch entry of the type has no such cost.
- **Hop with no unsafe value:** no type of the list is unsafe at such a hop.
- **NBT that never changes:** `minecraft:custom_data` and `minecraft:bucket_entity_data` are safe
  at each hop. No hop changes them (`translation-nbt.md`, TRN-NBT-002, TRN-HOP-001).
- **Hover:** a stack in the hover of a text never makes a type unsafe. The game uses such a stack
  only for its tooltip. A tooltip shows no sound and no block state, so no player sees a
  difference.

Provenance: `black_box_confirmed` (`docs/spec/fixtures/item-component-shapes.json`) for the types
of the list, `source_suggested` for the content of a tooltip, `design` for the rest. Reason: an
owner decision accepts no false match, and a never-matching claim costs one packet. Kind:
semantic. Confidence: medium.

---

## 3. The hops

### TRC-HOP-001: Never-matching claims of each hop

- **Observer:** a player.
- **Behavior:** each hop applies TRC-CLM-003. This table gives the rule of each hop. The hop
  document has the only list of its unsafe values and of its types with no upper form. TRC-CLM-009
  adds the types that can hold such a value.

| Hop | Rule of the hop | Unsafe values |
|-----|-----------------|---------------|
| 769 to 770 | TR769-SB-002 | the client sends no hash, so the rule of the hop makes each claim |
| 770 to 771 | TR770-SB-004 | none |
| 771 to 772 | TR771-SB-002 | none |
| 772 to 773 | TR772-SB-004 | none |
| 773 to 774 | TR773-SB-003 | none |
| 774 to 775 | TR774-SB-004 | none |
| 775 to 776 | TR775-SB-003 | none |
| 776 to 777 | TR776-SB-006 | the rule lists them |
| 777 to 778 | TR777-SB-003 | the rule lists them |

- **Each hop:** an item or a type that the up hop cannot map gives a never-matching claim
  (TRC-CLM-003, cases 2 and 3).
- **769 to 770:** a 1.21.4 client sends full stacks and no hash, so the up hop makes each claim. A
  stack with no patch gives a claim with no entries. Such a claim matches only a stack with no patch,
  so it is no false match. An empty cursor after a never-matching claim also gives a never-matching
  claim, which is an exception to TRC-CLM-002.

Provenance: `design`. Reason: one list in one place cannot differ from a second list. The hop
document gives the provenance of each form. Kind: semantic. Confidence: medium.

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

- **TRC-Q-02: Other clicks** (TRC-CLM-001). Repeat TRC-EXP-001 with the click modes quick move,
  swap, throw, clone and drag, with a menu other than the player inventory, and with a second click
  on the same stack before the answer.
