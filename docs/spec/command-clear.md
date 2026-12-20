# The `clear` command

Version: see `assets/minecraft/version.json`.

This document states the command `clear`. It states the tree, the parse of the arguments, the
search of the holders of a player, the removal, the feedback and the result. It also states
the item predicate forms that `clear` reads in this version of the document. It does not
prescribe an architecture.

## 0. Conventions

- **Tree**, **literal**, **argument**, **source**, **error**: as `command-parser.md` defines them.
- **Online player**, **display name**: as `command-say.md`, section 0, defines them.
- **Target**: each player that the argument `targets` selects (CLR-003).
- **Item predicate**: the value of the argument `item`. It tells which stacks a run selects
  (CLR-004, CLR-006).
- **Limit**: the value of the argument `maxCount`. Without `maxCount`, a run has no limit.
- **Query**: a run with the limit 0. A query counts the selected items, and it removes none.
- **Holders of a player**: the player inventory, the craft grid and the cursor
  (`inventory.md`, INV-SLT-002), and the body slot and the saddle slot of the player
  (`equipment.md`, EQP-SLT-001). The craft result is not a holder of this document.
- **Value of a target**: the number of items that the run removes from the target, or for a
  query, the number of items that it counts (CLR-008).
- **Total**: the sum of the values of all targets of one run.
- Provenance labels: `registry.md`, section 0.3. ID prefix: `CLR`. The experiments are in
  section 4. A step name in a provenance line names a step of the trace of CLR-E1.

## 1. Scope

This document states `clear` on a dedicated server. A command block as the source is out of
scope.

The argument type `minecraft:item_predicate` has a list of conditions after the item part, in
square brackets. This document states only the item part (CLR-004). The conditions are
Unresolved (U1). The command `execute if items` reads the same argument type.
`command-execute.md`, CMD-EX-064, states that command.

---

## 2. Tree and parse

### CLR-001: Tree

- **Behavior:** the server publishes this subtree under the root, in the `commands` packet:

| Node | Kind | Executable | Parser (id) | Properties |
|------|------|------------|-------------|------------|
| `clear` | literal | yes | none | none |
| `targets` | argument | yes | `minecraft:entity` (12) | players only, not single: flags `0x02` |
| `item` | argument | yes | `minecraft:item_predicate` (25) | none |
| `maxCount` | argument | yes | `minecraft:integer` (24) | minimum 0, no maximum: flags `0x01`, then the minimum `0` |

- Below `clear`, each node is the only child of the node above it. No node has a redirect or
  suggestion data.
  The flag byte of the literal is `0x25`, and the flag byte of each argument is `0x06`.
- **Postconditions:** the four forms of the command are `clear`, `clear <targets>`,
  `clear <targets> <item>` and `clear <targets> <item> <maxCount>`.

Provenance: `black_box_confirmed` (`join-alpha`, `join-bravo`). Kind: wire. Confidence: high.

### CLR-002: Permission

- **Behavior:** the literal `clear` has the level `gamemasters` (`command-permissions.md`,
  PERM-CMD-001). A player without that level gets a tree without the subtree of CLR-001.
- **Edge cases:** a player who is not an operator sends `clear`. The command fails with
  `command.unknown.command` at the position 0 (`commands-packet.md`, CMDP-EXEC-003).

Provenance: `black_box_confirmed` (`join-charlie`, `no-permission`). Kind: client agreement.
Confidence: high.

### CLR-003: Targets

- **Behavior:**
  1. Without `targets`, the target is the source. If the source is not a player, the command
     fails with `permissions.requires.player`. The error has no position.
  2. With `targets`, the targets are the players that the selector finds
     (`argument-entity.md`, ARG-ENT-014), in that order. If the selector finds none, the command
     fails with `argument.entity.notfound.player`. The error has no position.
  3. A selector that includes entities, and that is not `@s`, fails in the parse with
     `argument.player.entities` (`argument-entity.md`, ARG-ENT-010 and ARG-ENT-DEV-002).
- **Postconditions:**
  - The selectors `@a`, `@p`, `@r`, `@s` and a name do not test whether a player is alive
    (`argument-entity.md`, ARG-ENT-023).
  - When a target is in another dimension than the source dimension, the command fails with
    `command.failed` and changes no target (`command-execute.md`, CMD-EX-073).
- **Edge cases:**
  - The console runs `clear`. It fails with `permissions.requires.player`.
  - A player runs `clear @a[name=nobody]`. It fails with `argument.entity.notfound.player`.
  - A player runs `clear @e`. It fails with `argument.player.entities`.

Provenance: `black_box_confirmed` (`console-no-target`, `no-match`, `not-players`). Kind:
semantic. Confidence: high. The target in another dimension: `design`, kind deviation
(`command-execute.md`, CMD-EX-DEV-004).

### CLR-004: The item part of an item predicate

- **Behavior:** the parse reads one of these forms at the cursor:
  1. `*`: the **any** form.
  2. `#`, then an identifier (`argument-resource.md`, ARG-RES-001): the **tag** form. The
     identifier names a tag of the item registry. If the tag does not exist, fail with
     `arguments.item.tag.unknown`, with the identifier as the argument.
  3. An identifier (ARG-RES-001): the **item** form. If the item registry has no entry with
     this identifier, fail with `argument.item.id.invalid`, with the identifier as the argument.
- The argument of each error is the full identifier, with its namespace. The position of each
  error is after the identifier.
- When the next character is `[`, the conditions follow. This document does not state them (U1).
- Else the argument ends after the item part. The next character must be the end of the input
  or a space (`command-parser.md`).
- **Edge cases:**

| Command | Result |
|---------|--------|
| `clear @s stone` | the item form, `minecraft:stone` |
| `clear @s #minecraft:head_armor` | the tag form |
| `clear @s *` | the any form |
| `clear @s nope 1` | `argument.item.id.invalid` with `minecraft:nope`, position before ` 1` |
| `clear @s #nope 1` | `arguments.item.tag.unknown` with `minecraft:nope`, position before ` 1` |
| `clear @s stone,1` | `command.expected.separator`, position before `,1` |
| `clear @s stone 1 x` | `command.unknown.argument`, position before `x` |

Provenance: `source_suggested_black_box_confirmed` (`tag`, `any-query`, `unknown-item`,
`unknown-item-position`, `unknown-tag`, `unknown-tag-position`, `no-space-after-item`,
`trailing`). Kind: client agreement. Confidence: high.

### CLR-005: The limit

- **Behavior:** `maxCount` is an integer with the minimum 0 (`command-parser.md`). A value below
  0 fails with `argument.integer.low`, with the arguments 0 and the value. The position is the
  start of the value.
- **Edge cases:** `clear @s stone -1` fails with `argument.integer.low`, with 0 and -1, at the
  position before `-1`.

Provenance: `black_box_confirmed` (`negative-count`). Kind: client agreement. Confidence: high.

---

## 3. Run

### CLR-006: A selected stack

- **Behavior:** a stack is selected when it is not empty, and the item part selects it:
  - the item form: the item of the stack is that item;
  - the tag form: the item of the stack is in that tag;
  - the any form: each stack.
- **Postconditions:**
  - The item form and the tag form do not read the components of the stack. Thus `stone`
    selects a stone with a custom name.
  - An empty stack is never selected. Thus `clear @s minecraft:air` selects nothing.

Provenance: `source_suggested_black_box_confirmed` (`id-ignores-components`, `tag`, `air`).
Kind: semantic. Confidence: high.

### CLR-007: The order of the search

- **Behavior:** for each target, the run reads the slots of the holders in this order:
  1. the slots `0..40` of the player inventory, in the order of the index (`inventory.md`,
     INV-SLT-001);
  2. the body slot, then the saddle slot;
  3. the slots `0..3` of the craft grid;
  4. the cursor.
- **Postconditions:** the order tells which stacks a limit reaches (CLR-008).
- **Edge cases:** a player holds stone in these holders:
  - 64 stone in slot 0;
  - 6 stone in slot 1;
  - 5 stone in the off hand;
  - 3 stone in slot 0 of the craft grid;
  - 2 stone on the cursor.

  `clear @s stone 66` empties slot 0 and leaves 4 stone in slot 1. Then `clear @s stone 10`
  empties slot 1 and the off hand, and leaves 2 stone in the craft grid. The cursor keeps 2 stone.

Provenance: `source_suggested_black_box_confirmed` (`fill-holders`, `query-self`, `limit-main`,
`limit-order`, `after-order`). Kind: semantic. Confidence: high.

### CLR-008: Removal and count

- **Behavior:** for each target, in the order of the targets, set the value of the target to 0.
  Then, for each selected stack in the order of CLR-007:
  - For a query, add the count of the stack to the value. The stack does not change.
  - Without a limit, remove the full stack, and add its count to the value.
  - With a limit `L` above 0, remove `min(L − value, count)` items from the stack, and add that
    number to the value. A stack with no items left becomes the empty stack.
- **Postconditions:**
  - The limit applies to each target on its own. Thus `clear @a stone 1` with three players
    that each hold 2 stone removes one stone from each player. The total is 3.
  - A query counts with no limit.
  - The search does not read the contents of a container item, such as a bundle or a shulker
    box.
  - A removal from an equipment slot is not an equipment write of `equipment.md`, section 3.
    It plays no sound and emits no game event. The players who track the target receive the
    new stack, as `player-death.md`, PLD-EQP-004, states.
- **Edge cases:** a player runs `clear` with no other argument. The player holds these stacks:
  - a wolf armor in the body slot;
  - a saddle in the saddle slot;
  - 2 stone in the craft grid;
  - 2 stone on the cursor.

  The command removes 6 items. After it, the player has no equipment.

Provenance: `source_suggested_black_box_confirmed` (`any-query`, `all`, `after-all`,
`multiple`). `source_suggested` for the container items and for the sound and the game event.
Kind: semantic. Confidence: high.

### CLR-009: The client view

- **Behavior:** a run that is not a query sends the changed slots of each target. The comparison
  of `inventory.md`, INV-SYN-003, sends them, as INV-SYN-004 states for each writer of a slot.
- **Postconditions:**
  - A query sends no slot packet.
  - The vanilla server also sends the slot of the craft result after a run that is not a query,
    also when it removes nothing. A parity test does not compare that slot (`inventory.md`,
    INV-SLT-008).

Provenance: `source_suggested_black_box_confirmed` (the menu packets of `limit-main`,
`limit-order`, `all`, `none-single`, `multiple`). Kind: client agreement. Confidence: high.

### CLR-010: Feedback and result

- **Behavior:** after the removal from all targets:
  1. When the total is 0, the command fails with an error with no position. With one target,
     the error is `clear.failed.single`, with the display name of the target. With more than one
     target, it is `clear.failed.multiple`, with the number of targets.
  2. Else the command reports success with the broadcast flag set (`commands-packet.md`,
     CMDP-EXEC-004). Let `N` be the number of targets with a value above 0. When `N` is 1, the
     message has the key `.single`, with the total and the display name of that target. Else it
     has the key `.multiple`, with the total and `N`. The prefix of the key is
     `commands.clear.test` for a query, and `commands.clear.success` for each other run.
- **Postconditions:** the result of the run (`command-execute.md`, CMD-EX-040) is the total
  when the command succeeds, and 0 when it fails.
- **Edge cases:**

| Run, with three online players | Message |
|--------------------------------|---------|
| `clear @s stone 0` from a player with 80 stone | `commands.clear.test.single`, 80, the player |
| `clear @s stone 0` from a player with no stone | `clear.failed.single`, the player |
| `clear @a stone` and no player holds stone | `clear.failed.multiple`, 3 |
| `clear @a stone` and only `B` holds 3 stone | `commands.clear.success.single`, 3, `B` |
| `clear @a stone 0` and each player holds 2 stone | `commands.clear.test.multiple`, 6, 3 |
| `clear @a stone 1` and each player holds 2 stone | `commands.clear.success.multiple`, 3, 3 |

Provenance: `source_suggested_black_box_confirmed` (`query-self`, `after-order`, `none-single`,
`none-query`, `none-multiple`, `one-non-zero`, `multiple`). Kind: semantic. Confidence: high.

---

## 4. Experiments

Each experiment runs on the vanilla dedicated server of the game version of this document, in
offline mode.

| Id | Steps | Observed result | Rules |
|----|-------|-----------------|-------|
| CLR-E1 | Run the probe scenario `tools/mcrs_minecraft_probe/scenarios/clear.json`. It joins two operators and one player who is not an operator. The console fills the holders of one operator with `give` and `item replace`. The players and the console then run `clear` with each form of the rules, and the parse errors. | The trace `tools/mcrs_minecraft_probe/traces/clear.json` has the trees and the replies. It has the `chat.type.admin` messages and the menu packets. It has the inventory and equipment data after the runs. It has the results that `execute store` writes. | CLR-001 to CLR-010 |

The step `not-players` compares only the translation key (`argument-entity.md`, ARG-ENT-DEV-002).

---

## Intentional deviations

None in this document. CLR-003 uses ARG-ENT-DEV-002 of `argument-entity.md` and CMD-EX-DEV-004
of `command-execute.md`.

## Unresolved

- **U1.** The conditions of an item predicate, in square brackets after the item part: the
  component test with `=`, the predicate test with `~`, the existence test, the negation `!`,
  the alternatives `|`, the separator `,`, the pseudo component `count`, and their errors and
  positions. A later document `argument-item-predicate.md` states them. Until then, an
  implementation that reads `[` after the item part has no specified behaviour.
