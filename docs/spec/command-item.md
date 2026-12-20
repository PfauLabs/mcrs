# The `item` command

| Field | Value |
| --- | --- |
| Version | see `assets/minecraft/version.json` |
| Permission requirement | `gamemasters` ([command-permissions.md](command-permissions.md), `PERM-CMD-001`) |
| Parser ids | `minecraft:block_pos` (`1`), `minecraft:entity` (`12`), `minecraft:integer` (`24`), `minecraft:item_stack` (`28`), `minecraft:loot_modifier` (`30`), `minecraft:slot_source` (`50`) ([registries.json](../../assets/mcrs/reports/registries.json)) |
| Clientbound packets | `command_suggestions` (`16`), `commands` (`17`), `container_set_slot` (`21`), `set_cursor_item` (`99`), `set_equipment` (`105`), `sound` (`120`), `system_chat` (`125`) ([packets.json](../../assets/mcrs/reports/packets.json)) |

This document states the command `item`. It states the tree, the slot argument and the slots of
each holder. It also states the four modes, the count of changed slots, the messages and the
result. It does not prescribe an architecture.

## 0. Conventions

- **Tree**, **literal**, **argument**, **source**, **error**: as `command-parser.md` defines them.
- **Operator**: a player whose permission level satisfies `gamemasters` (`PERM-CMD-001`).
- **Display name** of an entity: the name that `command-execute.md` defines for a source with
  that entity. **Result**: as `command-execute.md` defines it.
- **Broadcast flag**: the feedback control of `commands-packet.md`, CMDP-EXEC-004.
- **Item text**: the `chat.square_brackets` text of a stack, as `command-give.md`, CMD-GIVE-013,
  states it.
- **Key set**: an entry of the registry `minecraft:context_key_set` (`loot.md`, LOOT-CTX-011).
  The key set `command_slot_source` has the parameters `origin` and `container`, and the optional
  parameter `this_entity`. The key set `command_modifier` has `origin`, and the optional
  parameter `this_entity` (`loot.md`, section 2).
- **Slot number**: an integer that names one slot of a holder.
- **Slot range**: a name of the table of CMD-ITEM-006 with its list of slot numbers.
- **Slot source**: a value of the registry `minecraft:slot_source` (`registry-fields.md`,
  REG-FLD-801 to REG-FLD-804). `loot.md`, LOOT-EVL-013, states how a slot source selects slots.
- **Holder**: a block entity or an entity that has slots. CMD-ITEM-008 and CMD-ITEM-009 state
  the slots of each holder.
- **Target**: a holder that the command writes. **Source holder**: a holder that the form `from`
  reads.
- **Selected slot**: a slot that the slot argument selects on a target, in the order of the
  selection.
- **Write**: one attempt to put a stack into one selected slot. The holder **accepts** or
  **refuses** the write.
- **Changed slot**: a selected slot whose write the holder accepts.
- **Mode**: one of the literals `replace`, `fill`, `override` and `modify`.
- **Empty stack**: as `item-stack.md` defines it.
- Provenance labels: `registry.md`, section 0.3. Kinds: `README.md`, section "Semantics, not
  accidents". ID prefix: `CMD-ITEM`. The experiments are in section 5.
- The trace `tools/mcrs_minecraft_probe/traces/item.json` is the record of experiment
  CMD-ITEM-E1. A step name in a provenance line names a step of that trace. The text "E2" in a
  provenance line names the console log of experiment CMD-ITEM-E2. The text "E3" names the trace
  `tools/mcrs_minecraft_probe/traces/item_effects.json` of experiment CMD-ITEM-E3.

---

## 1. Tree, permission and suggestions

### CMD-ITEM-001: Tree

```
item                                                    gamemasters; restricted
├── replace | fill | override
│   ├── entity
│   │   └── <target: minecraft:entity>                  single false, players_only false
│   │       └── <slots: minecraft:slot_source>          key set 5
│   │           ├── from  (as below)
│   │           └── with  (as below)
│   └── block
│       └── <target: minecraft:block_pos>
│           └── <slots: minecraft:slot_source>          key set 5
│               ├── from
│               │   ├── entity
│               │   │   └── <source: minecraft:entity>          single false, players_only false
│               │   │       └── <sourceSlots: minecraft:slot_source>    key set 5; executable
│               │   │           └── <modifier: minecraft:loot_modifier> key set 4; executable
│               │   └── block
│               │       └── <source: minecraft:block_pos>
│               │           └── <sourceSlots: minecraft:slot_source>    key set 5; executable
│               │               └── <modifier: minecraft:loot_modifier> key set 4; executable
│               └── with
│                   └── <item: minecraft:item_stack>                    executable
│                       └── <count: minecraft:integer>                  min 1, max 99; executable
└── modify
    ├── entity
    │   └── <target: minecraft:entity>                  single false, players_only false
    │       └── <slots: minecraft:slot_source>          key set 5
    │           └── <modifier: minecraft:loot_modifier> key set 4; executable
    └── block
        └── <target: minecraft:block_pos>
            └── <slots: minecraft:slot_source>          key set 5
                └── <modifier: minecraft:loot_modifier> key set 4; executable
```

- The children of `item` are `replace`, `fill`, `override` and `modify`, in this order. The
  children of each mode are `entity` and `block`, in this order. The children of the node
  `slots` of `replace`, `fill` and `override` are `from` and `with`, in this order.
- Key set 4 is `minecraft:command_modifier`. Key set 5 is `minecraft:command_slot_source`. The
  node carries the protocol id of the key set (`commands-packet.md`).
- Only the node `item` is restricted. No node has a suggestion type.
- When `count` is absent, the count is 1.

Provenance: `black_box_confirmed` (`join-alpha`: the tree of an operator). Kind: wire, client
agreement. Confidence: high.

### CMD-ITEM-002: Permission

- **Behavior:** a player who is not an operator gets a tree without the node `item`. When such a
  player sends `item replace entity @s hotbar.0 with stone`, the reply is the error
  `command.unknown.command` with the context of `commands-packet.md`, CMDP-EXEC-003. The context
  starts at position 0.
- **Postconditions:** the command does not run, and no slot changes.

Provenance: `black_box_confirmed` (`join-charlie`, `perm-non-operator`). Kind: wire. Confidence:
high.

### CMD-ITEM-003: Suggestions

- **Behavior:** the vanilla client sends a suggestion request for the nodes `slots`,
  `sourceSlots` and `modifier` (`argument-loot.md`, ARG-LOOT-006; `commands-packet.md`,
  CMDP-SUG-001).
  1. For a slot argument, the suggestions are of two kinds. The first kind is each name of the
     table of CMD-ITEM-006 that passes the filter of `command-parser.md`, CMD-SUG-008. The second
     kind follows ARG-LOOT-006 with the registry `minecraft:slot_source`. The range starts at the
     start of the argument.
  2. For `modifier`, the suggestions follow ARG-LOOT-006 with the registry
     `minecraft:item_modifier`.
  3. `command-parser.md`, CMD-SUG-006, sets the final order.
- **Edge cases:**
  - `/item replace entity @s armor.` gives the start 24, the length 6 and the suggestions
    `armor.*`, `armor.body`, `armor.chest`, `armor.feet`, `armor.head` and `armor.legs`.
  - The vanilla data pack has no item modifier. `/item modify entity @s hotbar.0 ` gives no
    suggestion.

Provenance: `black_box_confirmed` (`suggest-slots`, `suggest-slots-armor`, `suggest-modifier`).
Kind: client agreement. Confidence: high.

---

## 2. The slot argument

### CMD-ITEM-004: Read of the slot argument

- **Behavior:**
  1. Read each character from the cursor up to the first space or the end of the input.
  2. If the text is a name of the table of CMD-ITEM-006, the value is the slot range with that
     name. The cursor stays after the text.
  3. Else, put the cursor back at the start. Read the value as `argument-loot.md`, ARG-LOOT-001 to
     ARG-LOOT-003, state it, with the registry `minecraft:slot_source`. A named entry that the
     registry does not have fails with `argument.resource_or_id.no_such_element`, with the
     identifier and `minecraft:slot_source`. An inline definition that does not decode fails with
     `argument.resource_or_id.failed_to_parse`.
  4. Check the value against the key set `command_slot_source`, as `argument-loot.md`,
     ARG-LOOT-005, states it. A slot range passes this check. A value with a validation problem
     fails with `argument.resource.validation_failed`. The check runs when the command line is
     parsed, so a parse error of this check comes before each error of a run.
- **Postconditions:** the value of the argument is a slot source. Its **name** is one of these:
  - the name of the slot range of step 2;
  - the identifier of the named entry of step 3;
  - no name, for an inline definition.

  The errors of CMD-ITEM-020 show the name.
- **Edge cases:**

| Text | Result |
|------|--------|
| `container.0` | the slot range `container.0` |
| `villager.0` | `argument.resource_or_id.no_such_element` with `minecraft:villager.0` and `minecraft:slot_source` |
| `container.54` | `argument.resource_or_id.no_such_element` with `minecraft:container.54` |
| `Container.0` | `argument.resource_or_id.failed_to_parse` |
| `{type:"minecraft:nope"}` | `argument.resource_or_id.failed_to_parse` |
| `minecraft:nope` | `argument.resource_or_id.no_such_element` with `minecraft:nope` |
| `{type:"slot_range",source:"block_entity",slots:"hotbar.0"}` | `argument.resource.validation_failed` |
| `itemprobe:first_two`, a named entry | that entry, with the name `itemprobe:first_two` |

Provenance: `black_box_confirmed` (`player-container-0`, `player-villager-name`,
`player-container-54`, `player-upper-name`, `inline-bad-type`, `id-missing`,
`inline-block-entity-key`, `check-execute-slots`, `check-slots-not-container`; E2: the lines with
`itemprobe:first_two` and `itemprobe:missing`). Kind: wire for the error keys; semantic for the
order. Confidence: high.

### CMD-ITEM-005: Read of the modifier argument

- **Behavior:** the node `modifier` reads as `argument-loot.md`, ARG-LOOT-001 to ARG-LOOT-005,
  state it, with the registry `minecraft:item_modifier` and the key set `command_modifier`.
- **Postconditions:** the check of ARG-LOOT-005 runs for a named entry and for an inline
  definition, when the command line is parsed. It also runs when a condition of `execute` stops
  the chain before the command, and when the target or the slot does not exist.
- **Edge cases:**
  - `minecraft:nope` fails with `argument.resource_or_id.no_such_element`, with `minecraft:nope`
    and `minecraft:item_modifier`.
  - `{type:"minecraft:copy_name",source:"attacker"}` fails with
    `argument.resource.validation_failed`. A named entry with the same value also fails.

Provenance: `black_box_confirmed` (`modify-id-missing`, `from-modifier-id-missing`,
`modify-invalid-key`, `check-execute-modifier`, `check-modifier-no-target`; E2: the lines with
`itemprobe:missing` and `itemprobe:needs_attacker`). Kind: wire. Confidence: high.

### CMD-ITEM-006: Slot names

| Name | Slot numbers, in order |
|------|------------------------|
| `contents` | 0 |
| `container.0` to `container.53` | 0 to 53 |
| `container.*` | 0 to 53 |
| `hotbar.0` to `hotbar.8` | 0 to 8 |
| `hotbar.*` | 0 to 8 |
| `inventory.0` to `inventory.26` | 9 to 35 |
| `inventory.*` | 9 to 35 |
| `enderchest.0` to `enderchest.26` | 200 to 226 |
| `enderchest.*` | 200 to 226 |
| `mob.inventory.0` to `mob.inventory.7` | 300 to 307 |
| `mob.inventory.*` | 300 to 307 |
| `horse.0` to `horse.14` | 500 to 514 |
| `horse.*` | 500 to 514 |
| `weapon`, `weapon.mainhand` | 98 |
| `weapon.offhand` | 99 |
| `weapon.*` | 98, 99 |
| `armor.head` | 103 |
| `armor.chest` | 102 |
| `armor.legs` | 101 |
| `armor.feet` | 100 |
| `armor.body` | 105 |
| `armor.*` | 103, 102, 101, 100, 105 |
| `saddle` | 106 |
| `horse.chest` | 499 |
| `player.cursor` | 499 |
| `player.crafting.0` to `player.crafting.3` | 500 to 503 |
| `player.crafting.*` | 500 to 503 |

- **Behavior:** a name gives slot numbers only. The holder of CMD-ITEM-008 and CMD-ITEM-009
  decides what each number means. Thus two names with one number name the same slot of a holder.
- **Edge cases:** these names share numbers:

| Names | Number | Example |
|-------|--------|---------|
| `contents`, `container.0`, `hotbar.0` | 0 | on a player, slot 0 of the inventory; on a chest, slot 0; on an item entity, its stack |
| `container.N`, `hotbar.N` | N for N in 0 to 8 | `hotbar.1` on a chest is slot 1 of the chest |
| `container.N`, `inventory.(N - 9)` | N for N in 9 to 35 | on a player, one slot of the inventory |
| `horse.chest`, `player.cursor` | 499 | `horse.chest` on a player is the cursor; `player.cursor` on a donkey is the chest of the donkey |
| `horse.0` to `horse.3`, `player.crafting.0` to `player.crafting.3` | 500 to 503 | `horse.0` on a player is the crafting slot 0; `player.crafting.0` on a donkey is its slot `horse.0` |

Provenance: `black_box_confirmed` (`player-container-0`, `player-container-35`,
`player-hotbar-8`, `player-inventory-0`, `player-inventory-26`, `player-enderchest-0`,
`player-enderchest-26`, `player-weapon`, `player-weapon-offhand`, `player-armor-head-stone`,
`player-armor-legs`, `player-armor-feet`, `player-armor-body-wolf-armor`, `player-saddle`,
`player-cursor`, `player-crafting-0`, `player-crafting-3`, `player-horse-0`,
`player-horse-chest`, `player-contents`, `block-chest-hotbar`, `block-chest-contents`,
`entity-item-container`, `entity-cart-contents`, `entity-donkey-cursor`,
`entity-donkey-crafting`, `range-armor-override-air`, `entity-donkey-14`, `entity-donkey-15`,
`entity-villager-7`, `suggest-slots`). Kind: semantic. Confidence: high.

### CMD-ITEM-007: Selection

- **Behavior:** the command selects the slots of one holder with a slot source, as `loot.md`,
  LOOT-EVL-013, states it. The context has these parameters:
  - `origin`: the position of the command source;
  - `container`: the holder;
  - `this_entity`: the entity of the command source, when the source has an entity.
- A slot range selects each of its numbers that the holder has, in the order of the range. It
  skips each number that the holder does not have.
- A slot source with `source:"this"` selects slots of the entity of the command source, not slots
  of the holder.
- The selection of a target and the selection of a source holder use the same rule.
- An empty slot is a selected slot.
- **Edge cases:**
  - `item replace block 0 100 6 {type:"slot_range",source:"this",slots:"hotbar.3"} with dirt`
    from a player writes dirt into slot 3 of the inventory of that player. The reply is the
    message of the block at 0, 100, 6.
  - `execute as <armor stand> run item replace block <chest> itemprobe:self with stone`, where
    `itemprobe:self` is the range `weapon.mainhand` of `this`, puts stone into the main hand of
    the armor stand.
  - The console has no entity. With `itemprobe:self` it gets
    `commands.item.target.no_such_slot` with `itemprobe:self`.

Provenance: `black_box_confirmed` (`inline-range`, `inline-this-on-block`, `inline-limit`,
`inline-group`, `inline-empty`, `inline-filtered`, `inline-read`, `range-replace-one`,
`range-armor-fill-stone`; E2: the lines with `itemprobe:first_two` and `itemprobe:self`). Kind:
semantic. Confidence: high.

---

## 3. Holders

### CMD-ITEM-008: A block holder

- **Behavior:**
  1. Read the block position as `argument-coordinates.md` states it. A position that is not
     loaded fails with `argument.pos.unloaded`. A position outside the build height fails with
     `argument.pos.outofworld`.
  2. If the block entity at the position is not a container, fail. For a target, the error is
     `commands.item.target.not_a_container`. For a source holder, the error is
     `commands.item.source.not_a_container`. Each has the x, the y and the z of the position.
  3. A container with `n` slots has the slot numbers 0 to `n - 1`.
- **Postconditions:**
  - A double chest is two holders. Each half has 27 slots.
  - A stone, a lectern, an ender chest and air are not containers.
  - The size of a container is the size that the document of its block states. A jukebox and a
    decorated pot have one slot.
  - The command makes a slot access without a player, also when the command source is a player
    (`container-loot.md`, CTL-TRG-009).

Provenance: `black_box_confirmed` (`block-chest-0`, `block-chest-26`, `block-chest-27`,
`block-chest-weapon`, `block-double-27`, `block-double-26`, `block-stone`, `block-lectern`,
`block-ender-chest`, `block-air`, `block-unloaded`, `block-out-of-world`,
`block-jukebox-stone`, `block-jukebox-1`, `block-pot`, `block-bookshelf-book`,
`block-brewing-fuel`, `block-barrel-fill`, `block-read`). Kind: semantic. Confidence: high.

### CMD-ITEM-009: An entity holder

An entity has the slot numbers of each row that applies to it. An entity of no row has no slot.

| Entity | Slot numbers | Slot |
|--------|--------------|------|
| a player | 0 to 35 | the slot of the inventory with that index: 0 to 8 the hotbar, 9 to 35 the main inventory |
| a player | 200 to 226 | the slot `number - 200` of the ender chest |
| a player | 499 | the cursor stack of the open menu |
| a player | 500 to 503 | the slot `number - 500` of the 2 × 2 crafting grid of the inventory menu |
| each living entity, also a player and an armor stand | 98, 99, 100, 101, 102, 103, 105, 106 | the equipment slots main hand, off hand, feet, legs, chest, head, body and saddle (CMD-ITEM-010) |
| a villager, a wandering trader, a piglin, a pillager | `300 + i` for `i` less than the size of its inventory | slot `i` of the inventory of the mob: 8 slots, 5 for a pillager |
| a horse type with an inventory: a donkey, a mule, a llama, a trader llama | `500 + i` for `i` less than the size of its inventory | slot `i` of the inventory of the animal |
| a donkey, a mule, a llama, a trader llama | 499 | the chest of the animal (CMD-ITEM-011) |
| a chest minecart, a hopper minecart, a chest boat, a chest raft | 0 to `n - 1` | the slots of its container of `n` slots |
| an item entity, an item frame, a glow item frame, an item display | 0 | the stack of the entity |
| an arrow, a spectral arrow, a trident | 0 | the stack that a player gets on a pickup |
| a fireball, a small fireball | 0 | the stack that the client shows |

- **Behavior:** a horse type has no inventory slot without a chest. A donkey and a mule with a
  chest have 15 inventory slots. A llama and a trader llama with a chest have `3 × strength`
  inventory slots. A horse, a camel, a skeleton horse, a zombie horse and a nautilus have no
  inventory slot and no slot 499.
- **Postconditions:**
  - A marker and an allay have no slot of this table, except the equipment slots of the allay.
  - A block display has no slot.
- **Edge cases:** `horse.15` is not a name (CMD-ITEM-004). `horse.0` and `horse.chest` on a
  horse select no slot.

Provenance: `black_box_confirmed` (the steps `player-*` of CMD-ITEM-006, `player-mob-inventory`,
`entity-cow-container`, `entity-cow-hotbar`, `entity-horse-0`, `entity-horse-chest`,
`entity-donkey-0`, `entity-donkey-14`, `entity-villager-0`, `entity-villager-7`,
`entity-villager-container`, `entity-trader-0`, `entity-piglin-7`, `entity-allay-0`,
`entity-camel-0`, `entity-llama-2`, `entity-llama-3`, `entity-nautilus-0`, `entity-item-contents`,
`entity-item-weapon`, `entity-frame-contents`, `entity-display-contents`,
`entity-arrow-contents`, `entity-fireball-contents`, `entity-cart-0`, `entity-cart-27`,
`entity-boat-0`, `entity-boat-27`, `entity-marker`, `entity-read`; E2: the lines with the pillager,
the hopper minecart, the chest raft, the glow item frame, the spectral arrow, the trident, the
fireball and the block display). Kind: semantic. Confidence: high.

### CMD-ITEM-010: Equipment slots

- **Behavior:** a write into an equipment slot of a living entity:
  1. The main hand, the off hand and the head accept each stack.
  2. The chest, the legs, the feet, the body and the saddle accept the empty stack. They accept a
     stack that is not empty when the **slot for the stack** of that entity is that slot.
  3. The slot for the stack is as `equipment.md`, EQP-SLT-002, states it. The slots that an
     entity can use are as EQP-SLT-001 states them.
- **Postconditions:** EQP-SLT-001 limits only the slots of step 2. Thus an armor stand that
  disables the head accepts stone in the head.
- **Edge cases:**

| Entity | Write | Result |
|--------|-------|--------|
| a cow | `armor.chest` with stone | refused: the slot for stone is the main hand |
| a cow | `armor.chest` with `iron_chestplate` | accepted |
| a cow | `armor.body` with `wolf_armor`, `saddle` with `saddle` | accepted |
| a wolf | `armor.body` with `diamond_chestplate` | refused |
| a baby pig, a baby strider, a wild donkey, a wild mule, a baby camel | `saddle` with `saddle` | refused |
| a baby pig | `saddle` with air | accepted |
| a wild horse, a wild llama, a trader llama, a skeleton horse, a zombie horse, a wild camel, a camel husk | `saddle` with `saddle` | accepted |
| a wild nautilus, a wild zombie nautilus | `saddle` with `saddle` | refused |
| a tamed nautilus | `saddle` with `saddle`, `armor.body` with `iron_nautilus_armor` | accepted |
| a happy ghast | `armor.body` with `white_harness`, `saddle` with `saddle` | accepted |
| a baby happy ghast | `armor.body` with `white_harness` | refused |
| a sulfur cube, a baby sulfur cube | `armor.body` with dirt | accepted |
| a sulfur cube | `armor.body` with `diamond_chestplate` | refused |
| a sulfur cube | `armor.body` with `wolf_armor` | accepted |
| a baby sulfur cube | `armor.body` with `wolf_armor` | refused |
| an armor stand | `armor.body` with `wolf_armor`, `saddle` with `saddle` | refused |
| a player | `armor.chest` with stone, `armor.body` with stone | refused |
| a player | `armor.body` with `wolf_armor`, `saddle` with `saddle` | accepted |

Provenance: `black_box_confirmed` (`player-armor-head-stone`, `player-armor-chest-stone`,
`player-armor-chest-chestplate`, `player-armor-body-stone`, `player-armor-body-wolf-armor`,
`player-saddle`, `entity-cow-*`, `entity-pig-saddle`, `entity-baby-saddle`,
`entity-baby-saddle-air`, `entity-horse-saddle`, `entity-wild-horse-saddle`,
`entity-horse-body`, `entity-donkey-saddle`, `entity-wild-donkey-saddle`, `entity-wild-mule-saddle`,
`entity-wolf-body-armor`, `entity-wolf-body-plate`, `entity-stand-head`, `entity-stand-body`,
`entity-stand-saddle`, `entity-stand-disabled-head`, `entity-strider-saddle`,
`entity-baby-strider-saddle`, `entity-wild-camel-saddle`, `entity-camel-saddle`,
`entity-baby-camel-saddle`, `entity-camel-husk-saddle`, `entity-llama-body`,
`entity-trader-llama-saddle`, `entity-skeleton-horse-saddle`, `entity-zombie-horse-saddle`,
`entity-wild-nautilus-saddle`, `entity-nautilus-saddle`, `entity-nautilus-body`,
`entity-wild-zombie-nautilus-saddle`, `entity-happy-ghast-body`, `entity-happy-ghast-saddle`,
`entity-baby-happy-ghast-body`, `entity-sulfur-cube-body-dirt`, `entity-sulfur-cube-body-plate`,
`entity-baby-sulfur-cube-body`, `entity-sulfur-cube-body-armor`,
`entity-baby-sulfur-cube-body-armor`, `entity-read`). Kind: semantic. Confidence: high.

### CMD-ITEM-011: The chest slot of a chested horse type

- **Behavior:** slot 499 of a donkey, a mule, a llama and a trader llama:
  - It holds one `chest` when the animal has a chest. Else it holds the empty stack.
  - A write of the empty stack removes the chest. The animal then has no inventory slot, and the
    items of its inventory are removed. The write is accepted, also when the animal has no chest.
  - A write of a stack of the item `chest` gives the animal a chest. The write is accepted, also
    for an animal that is not tamed.
  - The slot refuses each other stack.
- **Postconditions:** the slot does not keep the count or the components of the stack. The
  animal gets a chest, not a stack.

Provenance: `black_box_confirmed` (`entity-donkey-chest-stone`, `entity-donkey-chest-chest`,
`entity-donkey-cursor`, `entity-wild-donkey-chest`, `entity-donkey-chest-air`,
`entity-donkey-chest-air-read`). Kind: semantic. Confidence: high.

### CMD-ITEM-012: Writes into the other slots

- **Behavior:** each slot of CMD-ITEM-008 and CMD-ITEM-009 that is not an equipment slot and
  not slot 499 of a chested horse type accepts each stack. The slot keeps the stack as it is:
  - The command ignores the items that a container lets a player or a hopper put into the slot.
  - The command ignores the maximum stack size of the container. The maximum stack size of the
    stack (`item-stack.md`) is the only limit (CMD-ITEM-014).
- **Postconditions:**
  - A jukebox keeps 5 stone in its slot. A decorated pot keeps 64 stone. A chiseled bookshelf
    keeps 3 books in one slot. The fuel slot of a brewing stand keeps stone.
  - An item entity whose stack becomes the empty stack is removed from the world. The message
    then shows the display name of the entity at the time of the reply, `block.minecraft.air`.
- **Edge cases:** CMD-ITEM-DEV-002 states the slots of a chiseled bookshelf.

Provenance: `black_box_confirmed` (`block-jukebox-stone`, `block-pot`, `block-bookshelf-book`,
`block-brewing-fuel`, `block-read`, `entity-item-air`, `entity-item-air-read`). Kind: semantic.
Confidence: high.

### CMD-ITEM-013: The slots of `contents` in a target

- **Behavior:** a slot source `contents` (`loot.md`, LOOT-EVL-013) selects slots inside the
  stack of a slot. A write into these slots changes the component of that stack:
  1. When the stack is empty, there is no slot (CMD-ITEM-DEV-003).
  2. Else, the slots are the entries of the component, in order. A stack without the component
     has the empty value of the component. For `modify` (CMD-ITEM-017), the slots are only these
     entries. Thus `modify` gives one stack for each entry, and steps 3 and 5.2 add no entry.
  3. For the component `minecraft:container`: when the entries end and stacks remain, the
     component gets a new entry for each next stack, up to 256 entries. Each new entry is a
     selected slot and a changed slot.
  4. For the component `minecraft:bundle_contents`, the write is as `bundle.md`, BND-SLT-001,
     states it.
  5. For the component `minecraft:charged_projectiles`:
     1. Each write into an entry is accepted, also the write of the empty stack.
     2. When the entries end and the sequence has more stacks, add new entries while the
        component has fewer than 1024 entries. Each attempt to add an entry is a selected slot.
        For each attempt, skip each empty stack of the sequence. When the rest of the sequence
        has no stack that is not empty, stop. Else add the next stack as a new entry. The new
        entry is a changed slot.
     3. After the writes, remove each empty entry.
  6. The new value of the component is the list of entries after the writes, as
     `item-stack.md` states for that component.
  7. When the writes change no slot, the stack keeps its components (CMD-ITEM-DEV-004).
- **Edge cases:**
  - `item fill entity @s {type:"contents",component:"container",slot_source:{type:"slot_range",slots:"hotbar.0"}} with stone`
    with an empty shulker box in `hotbar.0` changes 256 slots.
  - The same form with `replace` and `with dirt`, on a stone in the slot, changes 1 slot. The
    stone gets the component `minecraft:container` with one entry: dirt in slot 0.
  - `item fill` with `arrow` into the `charged_projectiles` of a crossbow without projectiles
    changes 1024 slots. The crossbow then has 1024 entries.
  - `item override` with stone into a crossbow with 3 arrows changes 3 slots. The crossbow then
    has one entry: stone.
  - `item fill` with `air` into a crossbow without projectiles has one selected slot and no
    changed slot. It fails with `commands.item.target.failed.known_item` (CMD-ITEM-019).
  - The form `from` with an empty stack and then stone gives one entry: stone. `bundle.md`,
    BND-SLT-001, has this case for `bundle_contents`. The step `crossbow-from-skips-empty`
    shows it for `charged_projectiles`.

Provenance: `black_box_confirmed` (`contents-replace`, `contents-no-component`,
`contents-read`; E3: `crossbow-*`). Kind: semantic; step 7 is a deviation (CMD-ITEM-DEV-004).
Confidence: high. `bundle.md` keeps the provenance of BND-SLT-001.

---

## 4. The run

### CMD-ITEM-014: The stack of `with`

- **Behavior:** the stack is the item of the node `item` with the count of the node `count`, as
  `item-stack.md`, STK-CMD-001 to STK-CMD-006, states it. A count above the maximum stack size
  fails with `arguments.item.overstacked` (STK-CNT-007). A stack that strict validation refuses
  fails with `arguments.item.malformed` (STK-VAL-001).
- **Postconditions:**
  - The count 0 fails with `argument.integer.low`, and the count 100 fails with
    `argument.integer.big`, when the line is parsed.
  - `with air` makes the empty stack. A write of it empties the slot.
  - `with air 2` fails with `arguments.item.overstacked` with `minecraft:air` and 1.
  - Each selected slot gets its own copy of the stack.

Provenance: `black_box_confirmed` (`count-64`, `count-65`, `count-99-patched`, `count-100`,
`count-0`, `count-negative`, `count-sword-2`, `count-malformed`, `count-air`, `count-air-2`,
`count-read`). Kind: wire for the error keys; semantic. Confidence: high.

### CMD-ITEM-015: The stacks of `from`

- **Behavior:**
  1. Find the source holders: the entities of `source` in the order of the entity argument, or the
     block of `source`.
  2. Select the slots of each source holder with `sourceSlots` (CMD-ITEM-007). The source stacks
     are a copy of the stack of each selected slot, in order, one source holder after the other.
     An empty stack is a source stack.
  3. When `modifier` is present, apply it to each source stack in order (`loot-functions.md`).
     The loot context has `origin` and `this_entity` of CMD-ITEM-007. Then cut the count of the
     result to its maximum stack size.
- **Postconditions:** `replace` and `fill` need at least one source stack. With none, the
  command fails with `commands.item.source.no_such_slot` with the name of `sourceSlots`, or with
  `commands.item.source.no_such_slot.unnamed` when it has no name. `override` needs no source
  stack.
- **Edge cases:**
  - The modifier `{type:"set_count",count:100}` on stone gives 64 stone.
  - An empty source slot gives the empty stack. `replace` with it empties the target slot.
  - `from entity @e[tag=cow,sort=nearest] weapon.mainhand` with two cows gives two stacks, the
    stack of the nearer cow first.

Provenance: `black_box_confirmed` (`from-block`, `from-block-modifier`, `from-modifier-over-max`,
`from-range-replace`, `from-read-1`, `from-empty-slot`, `from-entities`, `from-entities-read`,
`from-fill`, `from-fill-read`, `from-source-no-slot`, `from-source-no-slot-unnamed`,
`from-override-no-source-slot`, `from-override-read`; E2: the line with `from block` and
`itemprobe:none`). Kind: semantic. Confidence: high.

### CMD-ITEM-016: `replace`, `fill` and `override`

- **Behavior:** the stacks are the stack of `with` (CMD-ITEM-014), or the source stacks of
  `from` (CMD-ITEM-015). For each target, in the order of the targets:
  1. Start a new sequence of stacks from the first stack:
     - `replace`: the stacks in order, then no more stack.
     - `fill`: the stacks in order, again and again, with no end.
     - `override`: the stacks in order, then the empty stack with no end.
  2. Go through the selected slots in order. Stop when the sequence has no more stack. Else, take
     the next stack of the sequence and write it into the slot. A write that the holder refuses
     still uses its stack: the slot keeps its old stack, and the next slot gets the next stack of
     the sequence.
  3. The count of the target is the number of its changed slots.
- **Edge cases:**
  - `item replace entity @s hotbar.* with stone` changes 1 slot.
  - `item fill entity @s hotbar.* with dirt 3` changes 9 slots.
  - `item override entity @s hotbar.* with granite` writes granite into `hotbar.0` and the empty
    stack into `hotbar.1` to `hotbar.8`. It changes 9 slots.
  - `item fill entity @s armor.* with stone` on a player changes 1 slot: only the head accepts
    stone.
  - `item fill entity @s hotbar.* from entity @e[tag=cow,sort=nearest] weapon.mainhand` with two
    cows writes the two stacks one after the other into the 9 slots.
  - `item override entity @s armor.* with air` changes 5 slots.

Provenance: `black_box_confirmed` (`range-replace-one`, `range-fill-one`, `range-fill-read`,
`range-override-one`, `range-override-read`, `range-armor-replace`, `range-weapon-fill`,
`range-armor-fill-stone`, `range-armor-read`, `range-armor-override-air`,
`range-armor-override-read`, `block-barrel-range`, `block-barrel-fill`, `block-barrel-override`,
`from-fill`, `from-fill-read`, `multi-fill-range`, `refused-uses-stack`,
`refused-uses-stack-read`; E2: the lines with `itemprobe:first_two`). In `refused-uses-stack`, a
player with no armor has `iron_helmet`, `stone`, `iron_leggings` and `iron_boots` in `hotbar.0`
to `hotbar.3`. The player runs `item replace entity @s armor.* from entity @s hotbar.*`. The
chest refuses the stone, and the legs get the leggings. The feet get the boots, and the body gets
the empty stack of `hotbar.4`. The reply counts 4 slots. Kind: semantic. Confidence: high.

### CMD-ITEM-017: `modify`

- **Behavior:** for each target, in the order of the targets, and for each selected slot, in
  order:
  1. Apply the modifier to a copy of the stack of the slot (`loot-functions.md`). The loot
     context has `origin` and `this_entity` of CMD-ITEM-007.
  2. Cut the count of the result to its maximum stack size (`item-stack.md`, STK-CNT-007).
  3. Write the result into the slot. The count of the target is the number of its changed slots.
- **Postconditions:** a changed slot needs no change of the stack. A slot with the empty stack,
  and a slot whose stack does not change, each count when the holder accepts the write.
- **Edge cases:**
  - `{type:"set_count",count:100}` on 2 stone gives 64 stone.
  - `{type:"set_count",count:1,add:true}` on `hotbar.*` with 64 stone in `hotbar.0` and eight
    empty slots changes 9 slots. The stone stays at 64.
  - `{type:"set_item",item:"minecraft:stone"}` on `armor.chest` of a cow: the cow refuses, and
    the command fails with `commands.item.target.failed`.
  - A list of modifiers applies each modifier in order.

Provenance: `black_box_confirmed` (`modify-inline`, `modify-list`, `modify-empty-slot`,
`modify-no-change`, `modify-over-max`, `modify-range`, `modify-read`, `modify-multiple`,
`modify-refused`, `modify-this-entity`, `block-modify`; E2: the line with `itemprobe:three`).
Kind: semantic. Confidence: high.

### CMD-ITEM-018: The order of the checks

- **Behavior:** a run does these steps, in this order. The first step that fails gives the error.
  1. The checks of the parse: the arguments, the item form, the count range, and the checks of
     CMD-ITEM-004 and CMD-ITEM-005.
  2. Find the targets. An entity argument that finds no entity fails with
     `argument.entity.notfound.entity` (`argument-entity.md`). A block position fails as
     CMD-ITEM-008, step 1, states it.
  3. `from` only: find the source holders, with the errors of step 2.
  4. `with` only: make the stack (CMD-ITEM-014).
  5. `from` only: the check of CMD-ITEM-008, step 2, for a block source holder. Then the source
     stacks (CMD-ITEM-015), with the error `commands.item.source.no_such_slot`.
  6. For each target: the check of CMD-ITEM-008, step 2, for a block target. Then the writes
     (CMD-ITEM-016 or CMD-ITEM-017).
  7. The count of CMD-ITEM-019.
- **Edge cases:**

| Command | Error |
|---------|-------|
| `item replace entity @e[type=sheep] weapon with diamond_sword 2`, no sheep | `argument.entity.notfound.entity` |
| `item replace block 100000 0 100000 container.0 with diamond_sword 2`, not loaded | `argument.pos.unloaded` |
| `item replace block <stone> container.0 with diamond_sword 2` | `arguments.item.overstacked` |
| `item replace block <stone> mob.inventory.0 with stone` | `commands.item.target.not_a_container` |
| `item replace entity @e[type=goat] hotbar.0 from entity @e[type=sheep] weapon`, no goat and no sheep | `argument.entity.notfound.entity` for the target |
| `item replace block <lectern> container.0 from block <stone> container.0` | `commands.item.source.not_a_container` |
| `item replace block <stone> container.0 from block <chest> container.0` | `commands.item.target.not_a_container` |
| `item replace block <stone> container.0 from block <chest> {type:"empty"}` | `commands.item.source.no_such_slot.unnamed` |

Provenance: `black_box_confirmed` (`prec-not-found-overstack`, `prec-overstack-not-container`,
`prec-not-container-no-slot`, `prec-no-slot-failed`, `multi-not-found`, `from-source-not-found`,
`from-both-not-found`, `from-source-not-container`, `from-both-not-container`,
`from-target-not-container`, `from-target-not-container-no-source-slot`; E2: the line with
`100000`). Kind: semantic. Confidence: high.

### CMD-ITEM-019: The count and the errors of the writes

- **Behavior:** after the writes of all targets:
  1. If no target has a selected slot, fail with `commands.item.target.no_such_slot` with the
     name of the slot argument, or with `commands.item.target.no_such_slot.unnamed` when it has
     no name (CMD-ITEM-004).
  2. Else, if no target has a changed slot, fail. For `with` the error is
     `commands.item.target.failed.known_item` with the item text of the stack
     (CMD-ITEM-DEV-001). For `from` and `modify` the error is `commands.item.target.failed`,
     with no argument.
  3. Else, the run succeeds (CMD-ITEM-020).
- **Postconditions:** a write that the holder refuses still makes a selected slot. Thus a cow
  and a marker with `armor.chest` with stone give `commands.item.target.failed.known_item`.
- **Edge cases:** a marker with `weapon` gives `commands.item.target.no_such_slot` with
  `weapon`. `{type:"empty"}` gives `commands.item.target.no_such_slot.unnamed`.

Provenance: `black_box_confirmed` (`player-container-36`, `player-mob-inventory`,
`player-armor-chest-stone`, `inline-empty`, `multi-none-accepts`, `multi-no-slot`,
`prec-no-slot-failed`, `from-refused`, `from-no-target-slot`, `modify-no-slot`, `modify-refused`;
E2: the lines with `itemprobe:none`). Kind: wire. Confidence: high.

### CMD-ITEM-020: Messages

A run that succeeds sends one success message with the broadcast flag set. The **changed
targets** are the targets with one or more changed slots. The **total** is the sum of the changed
slots of all targets.

| Target | Form | Changed targets | Translation key | Arguments |
|--------|------|-----------------|-----------------|-----------|
| entity | `with` | 1 | `commands.item.entity.replace.success.single.known_item` | the total, the display name of the target, the item text |
| entity | `with` | 2 or more | `commands.item.entity.replace.success.multiple.known_item` | the number of changed targets, the item text |
| entity | `from` | 1 | `commands.item.entity.replace.success.single` | the total, the display name of the target |
| entity | `from` | 2 or more | `commands.item.entity.replace.success.multiple` | the number of changed targets |
| entity | `modify` | 1 | `commands.item.entity.modify.success.single` | the total, the display name of the target |
| entity | `modify` | 2 or more | `commands.item.entity.modify.success.multiple` | the number of changed targets |
| block | `with` | 1 | `commands.item.block.replace.success.known_item` | the total, x, y, z, the item text |
| block | `from` | 1 | `commands.item.block.replace.success` | the total, x, y, z |
| block | `modify` | 1 | `commands.item.block.modify.success` | the total, x, y, z |

- **Behavior:** `replace`, `fill` and `override` use the same keys. The item text is the text of
  the stack of `with`. For the empty stack it is the air name with no colour.
- **Postconditions:** a target with no changed slot is not in the message. Thus a pig that
  accepts a saddle and a baby pig that refuses it give the single message with the pig.
- Delivery to the source and to the other operators follows `commands-packet.md`,
  CMDP-EXEC-004. With `send_command_feedback` false, a player gets no message for its own run,
  and the console still prints the message of its run.

Provenance: `black_box_confirmed` (`player-container-0`, `entity-cow-mainhand`,
`multi-all-accept`, `multi-one-accepts`, `multi-one-has-slot`, `multi-fill-range`, `from-block`,
`from-entities`, `modify-inline`, `modify-multiple`, `block-chest-0`, `block-modify`, `count-air`,
`feedback-console`, `feedback-off`, `feedback-off-console`; E2: the line with `container.2` from
`container.1`). Kind: wire, client agreement. Confidence: high.

### CMD-ITEM-021: Result

- **Behavior:** a run that succeeds has the result of the total (CMD-ITEM-020) and the success 1.
  A run that fails has the result 0 and the success 0.
- **Postconditions:** a parse error prevents the run, so an `execute store` target keeps its
  value.
- **Edge cases:** `fill` of `hotbar.*` on one player stores 9. `replace` of `weapon` on two cows
  stores 2. `modify` of `inventory.*` stores 27. A run that fails with
  `commands.item.target.no_such_slot` stores 0 with `store result`, and a run that fails with
  `commands.item.target.failed.known_item` stores 0 with `store success`.

Provenance: `black_box_confirmed` (`result`). Kind: semantic. Confidence: high.

### CMD-ITEM-022: The inventory of a player target

- **Behavior:** a change of a slot of a player reaches the client of that player as
  `inventory.md`, INV-SYN-003 and INV-SYN-004, state it. The run of the command is a cause of a
  change as each other cause.
- **Postconditions:**
  - A slot of the inventory menu gives `container_set_slot` with the index of that menu:

    | Slots | Index |
    |-------|-------|
    | the hotbar `0` to `8` | 36 to 44 |
    | the main inventory | 9 to 35 |
    | the head, the chest, the legs and the feet | 5 to 8 |
    | the off hand | 45 |
    | the crafting grid | 1 to 4 |

  - At a change of the crafting grid, the result slot, index 0, follows `inventory.md`,
    INV-SLT-008.
  - The cursor gives `set_cursor_item`.
  - The ender chest, the body and the saddle are not in the inventory menu. A change of them
    gives no packet of the inventory menu.
  - A dead player is never a target. A source `from entity` can find a dead player
    and reads its slots (`player-death.md`, PLD-DTH-007).
  - Each other player who tracks a living entity gets `set_equipment` for a change of its
    equipment, as `player-death.md`, PLD-EQP-004, states it. A player target is such an entity
    for the other players.

Provenance: `black_box_confirmed` (`player-container-0`, `player-hotbar-8`, `player-inventory-0`,
`player-enderchest-0`, `player-weapon-offhand`, `player-armor-head-stone`,
`player-armor-chest-chestplate`, `player-armor-legs`, `player-armor-feet`,
`player-armor-body-wolf-armor`, `player-saddle`, `player-cursor`, `player-crafting-0`,
`player-crafting-3`; E3: `viewer-*`). The rules INV-SYN-003, INV-SYN-004 and PLD-EQP-004 keep
their own provenance. Kind:
client agreement. Confidence: high.

### CMD-ITEM-023: The effects of an equipment write

- **Behavior:** an accepted write into one of the slot numbers 98 to 103, 105 and 106 of a
  living entity (CMD-ITEM-009) is an equipment write (`equipment.md`, section 0). It has the
  effects of `equipment.md`, EQP-CHG-001 to EQP-CHG-003: the equip sound and the game events
  `equip` and `unequip`.
- **Postconditions:**
  - Each other write is not an equipment write. Thus a write into the slots `hotbar.*`,
    `inventory.*`, `enderchest.*`, `player.cursor` and `player.crafting.*` of a player has no
    effect of `equipment.md`, also for the selected slot of the hotbar.
- **Edge cases:**
  - `iron_chestplate` into `armor.chest` of a player gives `item.armor.equip_iron` in the category
    `player` (7). The same write again gives no sound.
  - Stone into `armor.head`, and `iron_chestplate` into `weapon.mainhand`, give no sound.
  - The empty stack gives no sound.
  - `diamond_helmet` into `armor.head` of an armor stand that is not silent gives
    `item.armor.equip_diamond` in the category `neutral` (6). A silent cow gives no sound. An armor
    stand that `execute summon` makes in the same command gives no sound.
  - A player in spectator mode gives no sound.
  - Stone with `equippable={slot:"mainhand",equip_sound:"block.note_block.bell"}` gives
    `block.note_block.bell` in `weapon.mainhand` of a player. In `hotbar.0` of the same player,
    with `hotbar.0` selected, it gives no sound.

Provenance: `black_box_confirmed` (`player-armor-chest-chestplate`,
`player-armor-body-wolf-armor`, `player-saddle`, `sound-player-chest`, `sound-player-same`,
`sound-player-head-stone`, `sound-player-mainhand-plate`, `sound-loud-stand-head`,
`sound-silent-cow-head`, `sound-player-chest-air`, `sound-spectator-chest`, `sound-first-tick`;
E3: `sound-player-hotbar-selected`, `sound-player-weapon-mainhand`, `event-*`). Kind: semantic. Confidence: high. The seed of the sound packet is unspecified.

---

## 5. Experiments

Each experiment runs on the vanilla dedicated server of the game version of this document, in
offline mode.

| Id | Steps | Observed result | Rules |
|----|-------|-----------------|-------|
| CMD-ITEM-E1 | Run the probe scenario `tools/mcrs_minecraft_probe/scenarios/item.json`. It joins two operators and one player who is not an operator, sets the difficulty to peaceful, places the containers and summons the entities. The steps send the command lines of the rules from a player and from the console. | The trace `tools/mcrs_minecraft_probe/traces/item.json` has the trees, the suggestions, the replies, the inventory packets, the sounds and the data of the holders that the rules state. | CMD-ITEM-001 to CMD-ITEM-023 |
| CMD-ITEM-E2 | Run `tools/vanilla-server/experiments/item-console/send.sh`. It loads a data pack with the slot sources `itemprobe:first_two` (the first two slots of `container.*`), `itemprobe:none` (`empty`) and `itemprobe:self` (`weapon.mainhand` of `this`), and the item modifiers `itemprobe:three` (`set_count` 3) and `itemprobe:needs_attacker` (`copy_name` of `attacker`). The console runs `queries.commands`. | `replace`, `fill` and `override` with `itemprobe:first_two` change 1, 2 and 2 slots. `itemprobe:none` gives `The target does not have slot itemprobe:none`, and as a source `The source does not have slot itemprobe:none`. `itemprobe:missing` gives `Can't find element 'itemprobe:missing' in registry 'minecraft:slot_source'`. `itemprobe:self` from the console gives `The target does not have slot itemprobe:self`, and through `execute as` an armor stand it puts stone into the main hand of the armor stand. `itemprobe:needs_attacker` gives `Argument validation failed`, also after an `execute if entity` that finds no entity. A pillager takes an arrow in `mob.inventory.4` and has no slot `mob.inventory.5`. A block that is not loaded gives `argument.pos.unloaded` before `arguments.item.overstacked`. A hopper minecart takes stone in `container.4` and has no `container.5`. A bamboo chest raft takes stone in `container.26` and has no `container.27`. A glow item frame, a spectral arrow, a trident and a fireball each take stone in `contents`. A block display has no slot `contents`. | CMD-ITEM-004, CMD-ITEM-005, CMD-ITEM-007, CMD-ITEM-009, CMD-ITEM-015 to CMD-ITEM-020 |
| CMD-ITEM-E3 | Run the probe scenario `tools/mcrs_minecraft_probe/scenarios/item_effects.json`. It is also experiment EQP-E1 of `equipment.md` and BND-E1 of `bundle.md`. The console steps `crossbow-*` write into the `charged_projectiles` of crossbows in the inventory of a player and read the slot with `data get entity`. The steps `sound-player-*` write an equippable stone into `hotbar.0` and into `weapon.mainhand`. The steps `viewer-*` change the equipment of a player and of a cow while a second player watches. | The trace `tools/mcrs_minecraft_probe/traces/item_effects.json` has the replies, the entries after each write, the sounds, and the `set_equipment` packets that each player gets. | CMD-ITEM-013, CMD-ITEM-022, CMD-ITEM-023, CMD-ITEM-DEV-004 |

---

## Intentional deviations

### CMD-ITEM-DEV-001: The argument of `commands.item.target.failed.known_item`

- **Rule**: CMD-ITEM-019.
- **Reference**: the argument is a plain string of the count and the identifier of the stack,
  for example `1 minecraft:stone`. A success message of the same command has the item text.
- **Reason**: the plain string is a debug form of the stack, not a text for a player. mcrs sends
  the item text of CMD-ITEM-020. Each other message of the command also has that text.
- **Visible to the client**: yes. The chat line shows `[Stone]` in place of `1 minecraft:stone`.
- **Bug reference**: none.
- **Test**: a differential test compares the translation key of the error, and not its argument.

### CMD-ITEM-DEV-002: A chiseled bookshelf refuses an item that is not a book

- **Rule**: CMD-ITEM-012.
- **Reference**: a write into a slot of a chiseled bookshelf can have a stack that is not in the
  item tag `minecraft:bookshelf_books`. Such a write keeps the slot as it was, but the slot counts
  as a changed slot.
  `item replace block <bookshelf> container.0 with stone` reports 1 slot, and the slot stays
  empty.
- **Reason**: the reply must agree with the state of the world. In mcrs a slot of a chiseled
  bookshelf refuses a stack that is not empty and not in `minecraft:bookshelf_books`. The write
  is then not a changed slot (CMD-ITEM-019), and that command fails with
  `commands.item.target.failed.known_item`.
- **Visible to the client**: yes, in the reply.
- **Bug reference**: none.
- **Test**: a differential test does not write an item that is not a book into a chiseled
  bookshelf.

### CMD-ITEM-DEV-003: The slots of `contents` in an empty stack

- **Rule**: CMD-ITEM-013.
- **Reference**: a slot source `contents` on a slot with the empty stack gives slots that a write
  can use. The write changes nothing, because the empty stack keeps no component, but it counts.
  `item replace entity @s {type:"contents",component:"bundle_contents",slot_source:{type:"slot_range",slots:"hotbar.1"}} with stone`
  with an empty `hotbar.1` reports 1 slot and changes nothing.
- **Reason**: the reply must agree with the state of the world, and `loot.md`, LOOT-EVL-013,
  gives no slot for a stack without the component. In mcrs the empty stack has no slot of
  `contents`. That command fails with `commands.item.target.no_such_slot.unnamed`.
- **Visible to the client**: yes, in the reply.
- **Bug reference**: none.
- **Test**: a differential test does not use `contents` on an empty slot.

### CMD-ITEM-DEV-004: A write into `contents` that changes no slot

- **Rule**: CMD-ITEM-013, step 7.
- **Reference**: the component gets its new value after each write into the slots `contents`,
  also when no write changes a slot. A stack without the component then gets the empty value of
  the component. `item replace entity @s {type:"contents",component:"bundle_contents",slot_source:{type:"slot_range",slots:"hotbar.1"}} with shulker_box`
  with stone in `hotbar.1` fails with `commands.item.target.failed.known_item`, but the stone gets
  `"minecraft:bundle_contents": []`.
- **Reason**: a write into `contents` that accepts no slot must not add or change a component of
  that stack. The new component changes the stack, for example its stacking with other stone,
  but the reply reports no changed slot. This deviation is about one stack only. It does not
  undo the writes of the same run into other stacks: an overflow (`bundle.md`, BND-SLT-003) can
  fail the command after such writes, and they stay.
- **Visible to the client**: yes, in the stack of the slot.
- **Bug reference**: none.
- **Test**: a differential test does not compare the stack after a write into `contents` that
  changes no slot.

## Unresolved

None.
