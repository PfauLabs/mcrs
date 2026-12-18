# Pick block: the pick of a block or an entity into the hotbar

Version: see `assets/minecraft/version.json`.

This document states what the server does when a player picks a block or an entity with the pick
key. The server finds the item of the target. It selects that item in the hotbar, or moves it into
the hotbar from the main section. In creative mode it can also create the item, and it can copy
the data of a block entity into the item. `inventory.md` states the slots, the menu indices and the
packets of the inventory. `reach.md` states the attribute ranges `R_b` and `R_e`. `item-stack.md`
states the item prototypes and the equality of two stacks.

## 0. Conventions

### 0.1 Terms

- **Picker**: the player who sends a pick request.
- **Pick request**: one serverbound `pick_item_from_block` or `pick_item_from_entity` packet.
- **Include data flag**: the boolean field of a pick request.
- **Pick item**: the stack that the server finds for the target of a pick request (PCK-BLK-002,
  PCK-ENT-002). A pick item has the count 1. It can be empty.
- **Eye**: the eye position of the picker on the server.
- **`P[n]`**, **hotbar**, **main section**: as `inventory.md`, INV-SLT-001, defines them. The
  hotbar is `P[0..8]`. The search of this document uses the slots `P[0..35]`. It does not use the
  armour slots `P[36..39]` and the off hand `P[40]`.
- **Selected slot**: as INV-SEL-001 of `inventory.md` defines it.
- **Enchanted stack**: a stack whose component `minecraft:enchantments` holds at least one
  enchantment. A stack with only `minecraft:stored_enchantments`, for example an enchanted book, is
  not an enchanted stack.
- **Placer item of a block**: the item whose prototype has the field `block_placer` with the id of
  that block (STK-PRO-002 of `item-stack.md`). No block has two placer items.
- **Saved form of a block entity**: the compound that `/data get block` shows for the block entity.
  It holds the keys `id`, `x`, `y` and `z`, the field `components`, and the keys of its type, for
  example `CustomName` and `Items` of a chest.
- **Entity item of an entity type**: the item whose prototype has the component
  `minecraft:entity_data` with the `id` of that entity type. No entity type has two entity items.

### 0.2 Provenance

The labels are those of `inventory-transactions.md`, section 0.2. Section 8 lists the experiments.
The experiments run through `tools/vanilla-server/experiments/pick-block/`. That folder has a
script for the vanilla server and a raw client (`run.sh`), a script for the vanilla client
(`vanilla.sh`) and a script that compares the sweeps with the rules of this document (`check.py`).

### 0.3 ID prefixes

| Prefix | Subject |
|--------|---------|
| `PCK-PKT` | the packets of a pick request and what the vanilla client sends |
| `PCK-CHK` | the checks that apply to each pick request |
| `PCK-BLK` | the pick of a block |
| `PCK-DAT` | the data of a block entity in the pick item |
| `PCK-ENT` | the pick of an entity |
| `PCK-INV` | the change of the inventory |
| `PCK-SYN` | the packets that the server sends back |

### 0.4 Scope

This document does not state these subjects:

- the selection of the target by the client (`reach.md`, RCH-TCK-001, and `client-block-breaking.md`);
- the key that sets the include data flag on the client;
- the triggers of advancements that a change of the inventory causes. A pick that adds a stack can
  grant an advancement, as each other change of the inventory can;
- the text of the message of `/fetchprofile entity` (PCK-ENT-003 sends it).

## 1. Packets

### PCK-PKT-001: The serverbound packets

| Packet | Play id | Fields |
|--------|---------|--------|
| `pick_item_from_block` | 36 | the position, a Long; the include data flag, a Boolean |
| `pick_item_from_entity` | 37 | the entity id, a VarInt; the include data flag, a Boolean |

The position has `x` in the bits 38 to 63, `z` in the bits 12 to 37 and `y` in the bits 0 to 11,
each in two's complement.

Provenance: black_box_confirmed: `assets/mcrs/reports/packets.json`, E1 and E5. Kind: wire.

### PCK-PKT-002: What the vanilla client sends

When the player presses the pick key and the target of the client is a block, the vanilla client
sends `pick_item_from_block` with the position of that block. A plain press sends the include data
flag false. The client sends the request in creative, survival and spectator mode. It does not
change its inventory or its selected slot before the reply. It sends no `set_carried_item` packet
for the reply.

Provenance: black_box_confirmed (E5). Kind: client agreement.

## 2. Common checks

### PCK-CHK-001: A spectator or a dead player gets no result

The server ignores a pick request from a spectator. The inventory and the selected slot do not
change, and the server sends no packet back. PLD-DEV-008 of `player-death.md` states the same for a
dead player.

Provenance: design (deviation D1). Kind: deviation.

### PCK-CHK-002: Adventure mode

In adventure mode, a pick request has the result of survival mode.

Provenance: black_box_confirmed (E1, case `a-main-match`). Kind: semantic.

## 3. The pick of a block

### PCK-BLK-001: Range

Let `d` be the nearest distance from the eye to the cube of the block at the position of the
request. The server accepts the request when `d` is less than `R_b + 1.0`. With the base values of
RCH-RNG-001, the limit is 5.5 in survival mode and 6.0 in creative mode. When the server does not
accept the request, the inventory does not change, and the server sends no packet back.

Provenance: black_box_confirmed (E2). Kind: semantic.

### PCK-BLK-002: The pick item of a block

The pick item of a block state is the first result of this list that applies:

1. The block has a row in the table of PCK-BLK-003. The pick item is the item of that row.
2. The block has a placer item. The pick item is that item.
3. The id of the block contains `wall_`, and the id without its first `wall_` names a block with a
   placer item. The pick item is that placer item. For example, `minecraft:oak_wall_sign` gives
   `minecraft:oak_sign`, and `minecraft:wall_torch` gives `minecraft:torch`.
4. Else the pick item is empty.

When the pick item is empty, the request has no result, and the server sends no packet back. Air
and `minecraft:end_portal` are examples.

Provenance: black_box_confirmed (E3: the sweep of each block; `check.py blocks` lists each block
where rule 2 or 3 does not give the item, and these are the rows of PCK-BLK-003; E1: cases `s-air`
and `c-no-item`). Kind: semantic.

### PCK-BLK-003: Blocks with another item

| Block | Pick item |
|-------|-----------|
| `minecraft:attached_pumpkin_stem` | `minecraft:pumpkin_seeds` |
| `minecraft:attached_melon_stem` | `minecraft:melon_seeds` |
| `minecraft:tall_seagrass` | `minecraft:seagrass` |
| `minecraft:bamboo_sapling` | `minecraft:bamboo` |
| `minecraft:big_dripleaf_stem` | `minecraft:big_dripleaf` |
| `minecraft:kelp_plant` | `minecraft:kelp` |
| `minecraft:weeping_vines_plant` | `minecraft:weeping_vines` |
| `minecraft:twisting_vines_plant` | `minecraft:twisting_vines` |
| `minecraft:cave_vines_plant` | `minecraft:glow_berries` |
| `minecraft:water_cauldron`, `minecraft:lava_cauldron`, `minecraft:powder_snow_cauldron` | `minecraft:cauldron` |
| `minecraft:candle_cake` and each `minecraft:<colour>_candle_cake` | `minecraft:cake` |
| `minecraft:piston_head` with `type=normal` | `minecraft:piston` |
| `minecraft:piston_head` with `type=sticky` | `minecraft:sticky_piston` |
| `minecraft:potted_azalea_bush` | `minecraft:azalea` |
| `minecraft:potted_flowering_azalea_bush` | `minecraft:flowering_azalea` |
| each other `minecraft:potted_<p>` | the placer item of the block `minecraft:<p>`, for example `minecraft:potted_poppy` gives `minecraft:poppy` |

The block `minecraft:flower_pot` gives `minecraft:flower_pot` by rule 2. The blocks
`minecraft:moving_piston`, `minecraft:nether_portal`, `minecraft:end_gateway`,
`minecraft:frosted_ice`, `minecraft:soul_fire`, the fluids and the kinds of air have no placer
item, so rule 4 gives the empty pick item. The sweep of E3 places each of the 63 blocks whose id
contains `wall_`, and rule 3 gives the item of each.

Provenance: black_box_confirmed (E3; E1: the cases `b-…` place the plant bodies with their
neighbours, and soul fire on soul soil, because the sweep of E3 cannot keep these states).
Kind: semantic.

### PCK-BLK-004: Components from the block state

These blocks add the component `minecraft:block_state` to the pick item. The value holds one
property of the block state, as a string.

| Block | Property | Include data flag |
|-------|----------|-------------------|
| `minecraft:light` | `level` | not read |
| `minecraft:test_block` | `mode` | not read |
| `minecraft:copper_golem_statue`, `minecraft:exposed_copper_golem_statue`, `minecraft:weathered_copper_golem_statue`, `minecraft:oxidized_copper_golem_statue` and the four `minecraft:waxed_…` forms of these | `copper_golem_pose` | not read |
| `minecraft:beehive`, `minecraft:bee_nest` | `honey_level` | only when PCK-DAT-001 applies |

For example, a pick of `minecraft:light[level=7]` gives the light item with the component
`minecraft:block_state` `{level:"7"}`. The prototype of each of these items has a default
`minecraft:block_state`: `level` 15, `mode` `start`, `copper_golem_pose` `standing` and
`honey_level` 0. A value that is equal to that default does not appear in the component patch of
the pick item (`item-stack.md`). Thus a pick of a light of level 15 gives a stack that has the same
item and components as a plain light item, and the search of PCK-INV-001 finds that plain item.

Provenance: black_box_confirmed (E1: cases `d-light`, `d-test-block`, `d-copper-statue`,
`d-statue-named`, `d-beehive`, `d-beehive-no-flag`, `s-light-plain`, `s-statue-plain`). Kind:
semantic.

### PCK-BLK-005: Components from a block entity without the flag

These blocks take components from their block entity also when the include data flag is false:

- A banner, standing or on a wall, and a copper golem statue of PCK-BLK-004: the pick item gets
  each component that the block entity keeps in its field `components`, and then each component of
  PCK-DAT-003 for its type. For a banner, these are `minecraft:banner_patterns` and
  `minecraft:custom_name` when the block entity has them. A statue has no component of PCK-DAT-003.
- A decorated pot: the pick item gets `minecraft:pot_decorations` with the sherds of the block
  entity. The other components of the pot come only with PCK-DAT-001. A pot that a player places
  from a plain item has four bricks as sherds, which is the default of the prototype. Thus its pick
  item has the same item and components as a plain pot item. A pot with no sherds, for example a
  pot that `/setblock` places, gives `minecraft:pot_decorations` `{}` (PCK-DAT-012).

The other blocks with a block entity give the pick item of PCK-BLK-002 with no component from the
block entity. For example, a chest that holds items and has a custom name gives a plain chest, and
a player head with a profile gives a plain player head.

Provenance: black_box_confirmed (E1: cases `d-banner-no-flag`, `d-statue-components`,
`d-pot-no-flag`, `s-pot-plain`, `d-chest-no-flag`, `d-skull-no-flag`; E6: case
`v-pot-plain-no-flag`). Kind: semantic.

## 4. The data of a block entity

### PCK-DAT-001: When the server copies the data

The server copies the data of the block entity into the pick item when all these conditions are
true:

- the request is `pick_item_from_block`, and its include data flag is true;
- the picker is in creative mode;
- the block at the position has a block entity.

The copy does not need a permission level. When the picker is not in creative mode, the
server handles the request as with the flag false.

Provenance: black_box_confirmed (E1: cases `d-chest`, `d-chest-deop`, `s-include-data`). Kind:
semantic.

### PCK-DAT-002: What the server copies

The server adds these components to the pick item, in this order. A later component replaces an
earlier component of the same type.

1. `minecraft:block_entity_data`, when the saved form of the block entity keeps a key after these
   removals: the keys `id`, `x`, `y`, `z` and `components`, and each key of PCK-DAT-003 for the
   type of the block entity. The value is the remainder with the key `id` of the block entity
   type. When no key remains, the pick item has no component `minecraft:block_entity_data`.
2. Each component that the block entity keeps in its field `components`. For example, a chest
   with `components:{"minecraft:lore":["kept"]}` gives a chest item with that lore.
3. Each component of PCK-DAT-003 for the type of the block entity, with the value that PCK-DAT-005
   to PCK-DAT-013 state.

For example, a chest with `CustomName:"a"` and `components:{"minecraft:custom_name":"b"}` gives a
chest item with the custom name `a`.

A component that has the default value of the prototype of the item does not appear in the
component patch of the pick item (`item-stack.md`). For example, the default back text of a sign
does not give `minecraft:sign_text_back`. An empty `minecraft:container` is the default of the
chest prototype, but the copper chest prototype has no `minecraft:container`. Thus each pick with
data of a copper chest gives `minecraft:container` in the patch, also when the chest is empty, and
the search of PCK-INV-001 does not find a plain copper chest. A pick with data of an empty chest
gives no `minecraft:container`.

Provenance: black_box_confirmed (E1: cases `d-chest`, `d-chest-two-names`, `d-copper-chest-empty`,
`d-furnace`, `d-sign`, `d-command-block`, `d-spawner`, `d-campfire`, `d-beacon`, `d-pot`; E4).
Kind: semantic.

### PCK-DAT-003: Keys that become components

For each block entity type of this table, the server removes the listed keys from the saved form
of PCK-DAT-002 step 1. The listed components go into the pick item by PCK-DAT-002 step 3.
PCK-DAT-005 to PCK-DAT-013 state the value of each component. A type can give a component also
when its key is not in the saved form, for example the empty `minecraft:container` of a copper chest.

| Block entity type | Key of the saved form | Component |
|-------------------|-----------------------|-----------|
| `minecraft:chest`, `minecraft:trapped_chest`, `minecraft:barrel`, `minecraft:dispenser`, `minecraft:dropper`, `minecraft:hopper`, `minecraft:shulker_box`, `minecraft:crafter` | `CustomName`, `lock`, `Items`, `LootTable` with `LootTableSeed` | `minecraft:custom_name`, `minecraft:lock`, `minecraft:container`, `minecraft:container_loot` |
| `minecraft:furnace`, `minecraft:smoker`, `minecraft:blast_furnace`, `minecraft:brewing_stand` | `CustomName`, `lock`, `Items` | `minecraft:custom_name`, `minecraft:lock`, `minecraft:container` |
| `minecraft:beacon` | `CustomName`, `lock` | `minecraft:custom_name`, `minecraft:lock` |
| `minecraft:enchanting_table` | `CustomName` | `minecraft:custom_name` |
| `minecraft:command_block` | `CustomName` | `minecraft:custom_name` |
| `minecraft:banner` | `CustomName`, `patterns` | `minecraft:custom_name`, `minecraft:banner_patterns` |
| `minecraft:skull` | `custom_name`, `profile`, `note_block_sound` | `minecraft:custom_name`, `minecraft:profile`, `minecraft:note_block_sound` |
| `minecraft:sign`, `minecraft:hanging_sign` | `front_text`, `back_text`, `is_waxed` | `minecraft:sign_text_front`, `minecraft:sign_text_back`, `minecraft:waxed` |
| `minecraft:beehive` | `bees` | `minecraft:bees` |
| `minecraft:decorated_pot` | `sherds`, `item` | `minecraft:pot_decorations`, `minecraft:container` |
| `minecraft:campfire`, `minecraft:chiseled_bookshelf`, `minecraft:shelf` | `Items` | `minecraft:container` |

The block entity type `minecraft:chest` includes the eight copper chests. The type
`minecraft:command_block` includes the repeating and the chain command blocks. A command block
also removes its keys `powered` and `conditionMet`, and these keys give no component. Each other
block entity type removes no key, and its keys stay in `minecraft:block_entity_data`. For example,
the keys `LootTable` and `LootTableSeed` of a decorated pot or of a suspicious block stay in
`minecraft:block_entity_data`.

For example, a pick with data of a furnace that holds iron ore gives a furnace item with
`minecraft:container`, and with `minecraft:block_entity_data` that holds the cooking keys of the
furnace.

Provenance: black_box_confirmed (E4: `check.py block_entities` prints the components and the keys
of `minecraft:block_entity_data` for each block entity type, in one pass with items and names and
in one pass with a loot table; E1: cases `d-furnace`, `d-sign` for `back_text`, `d-skull` for the
`custom_name` of a skull). Kind: semantic.

### PCK-DAT-004: A copy with data is a new stack

The search of PCK-INV-001 compares the pick item with the components of PCK-DAT-002. Thus a pick
with data of a chest that holds items does not find a plain chest in the inventory. In creative
mode, the server creates a new stack (PCK-INV-004).

Provenance: black_box_confirmed (E1: case `d-chest-match`). Kind: semantic.

### PCK-DAT-005: The source of the values

The values of PCK-DAT-006 to PCK-DAT-013 come from the saved form of the block entity at the time of
the pick. A value that changes with time, for example `ticks_in_hive` of a bee, has its value at the
time of the pick. No component refuses a value of the saved form. Thus a pick with data never gives
a plain item because of a value of the saved form.

A command or a save file can give the block entity a key or an element of a list that it refuses.
A refused key or element is not in the saved form. The other keys and elements stay in the saved
form, and they give their components. For example, a chest with `lock:"x"` and `CustomName:"n"`
gives a chest item with `minecraft:custom_name` and no `minecraft:lock`. The load can also replace
a refused value with another value. This document does not state that replacement or the load of a
block entity.

Provenance: source_suggested_black_box_confirmed (E6: cases `v-items-unknown`, `v-items-invalid`,
`v-lock-invalid`, `v-sign-invalid`, `v-skull-invalid`, `v-banner-invalid`, `v-pot-invalid`,
`v-bees-invalid`, `v-bees`). Kind: semantic.

### PCK-DAT-006: `Items` gives `minecraft:container`

`Items` is a list of maps. Each map holds the slot number `Slot`, a byte, and the fields `id`,
`count` and `components` of a stack. `minecraft:container` gets one map for each element of `Items`,
in the order of the slot numbers. The map has these fields:

- `slot`: the value of `Slot`, as an int;
- `item`: an item template with the `id`, the `count` and the `components` of the element.

The saved form of `minecraft:container` follows STK-SHP-053 and STK-SHP-050 of `item-stack.md`.
Thus a `count` of 1 is absent from `item`. When `Items` is empty or not in the saved form, the value is
the empty list. This rule applies to each type of PCK-DAT-003 with the key `Items`.

For example, a chest with
`Items:[{Slot:3b,id:"minecraft:dirt",count:2},{Slot:0b,id:"minecraft:stone",count:1}]` gives
`minecraft:container` with
`[{slot:0,item:{id:"minecraft:stone"}},{slot:3,item:{id:"minecraft:dirt",count:2}}]`. A shulker box
with a stack in `Slot` 26 gives a map with `slot` 26.

Provenance: source_suggested_black_box_confirmed (E6: cases `v-items`, `v-shulker`, `v-bookshelf`,
`v-shelf`, `v-crafter`, `v-brewing`; E1: cases `d-chest`, `d-furnace`, `d-campfire`). Kind: semantic.

### PCK-DAT-007: `LootTable` gives `minecraft:container_loot`

When the saved form has `LootTable`, `minecraft:container_loot` gets these fields (STK-SHP-055 of
`item-stack.md`):

- `loot_table`: the value of `LootTable`;
- `seed`: the value of `LootTableSeed`. When `LootTableSeed` is not in the saved form, or is 0,
  `seed` is absent.

A container with a loot table has no `Items` in its saved form. Thus its `minecraft:container` is the
empty list, and only a type without that prototype default shows it, for example the copper chest.
`LootTable` and `LootTableSeed` of a decorated pot or of a suspicious block give no component
(PCK-DAT-003).

For example, a barrel with `LootTable:"minecraft:chests/simple_dungeon",LootTableSeed:-1L` gives
`minecraft:container_loot` with `{loot_table:"minecraft:chests/simple_dungeon",seed:-1L}`. A chest
with the same `LootTable` and no seed gives `{loot_table:"minecraft:chests/simple_dungeon"}`.

Provenance: source_suggested_black_box_confirmed (E6: cases `v-loot-no-seed`, `v-loot-seed`,
`v-loot-copper`, `v-pot-loot`; E1: case `d-chest-loot`). Kind: semantic.

### PCK-DAT-008: The custom name and the lock

- `CustomName`, and `custom_name` of a skull, give `minecraft:custom_name` with the same text
  (STK-SHP-010 of `item-stack.md`).
- `lock` gives `minecraft:lock` with the same item predicate.
- When `lock` holds the empty item predicate `{}`, the pick item gets no `minecraft:lock`. The key
  `lock` still does not go into `minecraft:block_entity_data`.

For example, an enchanting table with `CustomName:{text:"e",italic:false}` gives
`minecraft:custom_name` with `{text:"e",italic:false}`. A chest or a beacon with `lock:{}` gives no
`minecraft:lock`.

Provenance: source_suggested_black_box_confirmed (E6: cases `v-enchanting`, `v-lock-empty`,
`v-beacon-lock-empty`, `v-command-block`, `v-brewing`; E1: cases `d-chest`, `d-beacon`). Kind:
semantic.

### PCK-DAT-009: A sign

- `front_text` gives `minecraft:sign_text_front`, and `back_text` gives `minecraft:sign_text_back`.
  The value is the same map, with `messages`, `color`, `has_glowing_text` and `filtered_messages`
  (STK-SHP-071 of `item-stack.md`).
- When `is_waxed` is true, the pick item gets `minecraft:waxed` with the value `{}`. When `is_waxed`
  is false, the pick item gets no `minecraft:waxed`.

A side with four empty messages, the colour black and no glow is the default of the prototype. That
side gives no component. This rule applies to the signs and the hanging signs, standing or on a wall.

For example, an oak hanging sign with `is_waxed:1b` and
`back_text:{messages:["a","b","c","d"],filtered_messages:["x","b","c","d"]}` gives
`minecraft:waxed` `{}` and `minecraft:sign_text_back`. That value has these messages and filtered
messages, the colour `black` and `has_glowing_text` false.

Provenance: source_suggested_black_box_confirmed (E6: cases `v-sign`, `v-sign-filtered`,
`v-sign-invalid`; E1: case `d-sign`). Kind: semantic.

### PCK-DAT-010: A skull or a head

- `profile` gives `minecraft:profile` with the same profile (STK-SHP-023 and STK-SHP-024 of
  `item-stack.md`).
- `note_block_sound` gives `minecraft:note_block_sound` with the same identifier.
- `custom_name` gives `minecraft:custom_name` (PCK-DAT-008).

The block entity type `minecraft:skull` includes each skull and each head, standing or on a wall. A
profile that a command gives as the string `"Target"` is in the saved form as `{name:"Target"}`, and
the pick item gets that map.

For example, a zombie wall head with `note_block_sound:"minecraft:block.note_block.bell"` gives a
zombie head with `minecraft:note_block_sound` `"minecraft:block.note_block.bell"`.

Provenance: source_suggested_black_box_confirmed (E6: cases `v-skull`, `v-skull-string`,
`v-skull-zombie`, `v-skull-invalid`; E1: case `d-skull`). Kind: semantic.

### PCK-DAT-011: A beehive or a bee nest

`bees` gives `minecraft:bees` with the same list of occupants. Each occupant has `entity_data`,
`ticks_in_hive` and `min_ticks_in_hive` (STK-SHP-056 of `item-stack.md`), with the values at the
time of the pick. The empty list is the default of the prototype, so a hive with no bee gives no
`minecraft:bees`. `flower_pos` stays in `minecraft:block_entity_data`. PCK-BLK-004 states
`minecraft:block_state` of a hive.

For example, a beehive with one bee with the `CustomName` `"b"` gives `minecraft:bees` with one
occupant whose `entity_data` is `{id:"minecraft:bee",CustomName:"b"}`.

Provenance: source_suggested_black_box_confirmed (E6: cases `v-bees`, `v-bees-invalid`,
`v-bees-empty`). Kind: semantic.

### PCK-DAT-012: A decorated pot

- `sherds` gives `minecraft:pot_decorations` with the same map. The map has the optional fields
  `back`, `left`, `right` and `front`, each an item template.
- When `sherds` is not in the saved form, the value is the map with no field, `{}`.
- `item` gives `minecraft:container` with one map: `slot` 0, and the stack of `item` as its item
  template (PCK-DAT-006). When `item` is not in the saved form, the value is the empty list.

The default of the prototype has four bricks as sherds. Thus a pot with no `sherds` gives
`minecraft:pot_decorations` `{}` in the component patch, also with the include data flag false
(PCK-BLK-005).

For example, a pot with `sherds:{front:"minecraft:angler_pottery_sherd",back:"minecraft:brick"}` and
`item:{id:"minecraft:dirt",count:1}` gives `minecraft:pot_decorations`
`{back:{id:"minecraft:brick"},front:{id:"minecraft:angler_pottery_sherd"}}` and `minecraft:container`
`[{slot:0,item:{id:"minecraft:dirt"}}]`.

Provenance: source_suggested_black_box_confirmed (E6: cases `v-pot`, `v-pot-loot`, `v-pot-invalid`,
`v-pot-plain`, `v-pot-plain-no-flag`; E1: case `d-pot`). Kind: semantic.

### PCK-DAT-013: A banner and a copper golem statue

- `patterns` of a banner gives `minecraft:banner_patterns` with the same list of layers, in the same
  order (STK-SHP-059 of `item-stack.md`). A banner with no layer gives no component, because the
  empty list is the default of the prototype.
- `CustomName` of a banner gives `minecraft:custom_name` (PCK-DAT-008).
- A copper golem statue has no key of PCK-DAT-003. Its custom name and its other components are in
  the field `components` of its saved form. They go into the pick item by PCK-DAT-002 step 2.
  A `CustomName` key is not in the saved form of a statue.

For example, a red banner with the layers `minecraft:stripe_top` in blue and `minecraft:creeper` in
white gives `minecraft:banner_patterns`
`[{pattern:"minecraft:stripe_top",color:"blue"},{pattern:"minecraft:creeper",color:"white"}]`.

Provenance: source_suggested_black_box_confirmed (E6: cases `v-banner`, `v-banner-empty`,
`v-banner-invalid`, `v-statue`; E1: cases `d-banner`, `d-statue-components`). Kind: semantic.

## 5. The pick of an entity

### PCK-ENT-001: Target and range

The entity id of the request names an entity in the dimension of the picker, or a part of an ender
dragon. A part counts as its dragon. Let `d` be the nearest distance from the eye to the box of the
entity or of the part. The server accepts the request when `d` is less than `R_e + 3.0`. With the
base values of RCH-RNG-001, the limit is 6.0 in survival mode and 8.0 in creative mode. When no
such entity exists, or when the server does not accept the request, the inventory does not change,
and the server sends no packet back.

Provenance: black_box_confirmed (E2; E1: cases `e-dragon-part-0` to `e-dragon-part-8`). Kind:
semantic.

### PCK-ENT-002: The pick item of an entity

The pick item of an entity is the first result of this list that applies:

1. An item frame or a glow item frame that holds a stack gives a copy of that stack with the count
   1 and all its components.
2. An empty item frame or glow item frame gives the item of the frame. When the frame has a custom
   name, the item gets that name as `minecraft:custom_name`.
3. A cushion gives the cushion item of its colour, for example `minecraft:red_cushion`.
4. The entity types of this table give the item of the table.

   | Entity type | Item |
   |-------------|------|
   | `minecraft:armor_stand` | `minecraft:armor_stand` |
   | `minecraft:end_crystal` | `minecraft:end_crystal` |
   | `minecraft:leash_knot` | `minecraft:lead` |
   | `minecraft:painting` | `minecraft:painting`, with no variant |
   | `minecraft:spawner_minecart` | `minecraft:minecart` |

5. The entity type has an entity item. The pick item is that item. This gives the spawn egg of a
   mob, and the item of a boat, a raft and each minecart other than the minecart with a spawner.
6. Else the pick item is empty. Players, mannequins, projectiles, item entities, displays and
   lightning bolts are examples.

The pick item does not depend on the include data flag or on the custom name of the entity. For
example, a pick of a pig with a custom name gives `minecraft:pig_spawn_egg` with no component.

When the pick item is empty, the inventory does not change, and the server sends no
`set_held_slot` packet.

Provenance: black_box_confirmed (E3: the sweep of each entity type; `check.py entities` lists the
entity types where rule 5 does not give the item; E1: cases `e-frame-item`, `e-frame-empty`,
`e-frame-unnamed`, `e-cushion-red`, `e-named-pig`, `e-pig`, `e-item`). Kind: semantic.

### PCK-ENT-003: The profile of a player or a mannequin

When all these conditions are true, the server sends to the picker alone the message that
`/fetchprofile entity` sends for the target:

- the server accepts the request (PCK-ENT-001);
- the include data flag is true;
- the picker is in creative mode and has the permission level 2 or more
  (`command-permissions.md`, PERM-LEVEL-001);
- the target is a player or a mannequin.

The message is a `system_chat` packet with the translation key `commands.fetchprofile.entity.success`.
The server does not send the message to the operators or to the console. The inventory does not
change, because the pick item of a player or a mannequin is empty.

Provenance: black_box_confirmed (E1: cases `e-player-data`, `e-mannequin-data`,
`e-player-data-survival`, `e-player-data-deop`, `e-player`; E1 with the permission level 1 and 2 of
the picker: case `e-player-data`). Kind: semantic.

## 6. The change of the inventory

### PCK-INV-001: The search

When the pick item is not empty, the server searches `P[0..35]` in the order of the index for the
first slot whose stack has the same item and components as the pick item (STK-EQ-001 of
`item-stack.md`). The count does not matter. The search does not use the armour slots and the off
hand.

Provenance: black_box_confirmed (E1: cases `s-hotbar-match`, `s-main-match`, `s-offhand-only`,
`s-armour-only`, `s-other-components`, `c-other-components`). Kind: semantic.

### PCK-INV-002: The suitable hotbar slot

The suitable hotbar slot is the first result of this list:

1. The first empty slot of the hotbar, in the order `s, s+1, …, 8, 0, …, s−1`, where `s` is the
   selected slot.
2. The first slot of the hotbar in the same order whose stack is not an enchanted stack.
3. The selected slot.

Provenance: black_box_confirmed (E1: cases `s-main-match-wrap`, `s-main-match-skip-enchanted`,
`s-main-match-all-enchanted`, `s-main-match-book`, `c-next-empty`, `c-hotbar-full-enchanted`).
Kind: semantic.

### PCK-INV-003: A stack that the picker holds

When the search finds a slot `n`:

- When `n` is in the hotbar, `n` becomes the selected slot. No stack moves.
- Else let `h` be the suitable hotbar slot. `h` becomes the selected slot, and the stacks of `P[h]`
  and `P[n]` change places.

This rule applies in each game mode that PCK-CHK-001 does not exclude.

Provenance: black_box_confirmed (E1: cases `s-hotbar-match`, `s-main-match`, `c-main-match`,
`e-pig-survival`, `s-wheat`). Kind: semantic.

### PCK-INV-004: A new stack in creative mode

When the search finds no slot and the picker is in creative mode:

1. Let `h` be the suitable hotbar slot. `h` becomes the selected slot.
2. When `P[h]` is not empty, its stack moves to the first empty slot of `P[0..35]`. When no slot is
   empty, the stack of `P[h]` is lost.
3. The pick item goes into `P[h]` with the count 1.

The loss at step 2 is the expected behaviour. A player in creative mode can create the lost stack
again, and the vanilla client shows the pick item in the selected slot after each pick in creative
mode.

When the search finds no slot and the picker is not in creative mode, no stack changes,
and the selected slot stays as it was.

Provenance: black_box_confirmed (E1: cases `c-empty`, `c-next-empty`, `c-hotbar-full`,
`c-hotbar-full-enchanted`, `c-all-full`, `c-max-one`, `s-no-match`). Kind: semantic.

## 7. Packets sent back

### PCK-SYN-001: The selected slot and the slots

After PCK-INV-001 to PCK-INV-004 for a pick item that is not empty, the server sends a
`set_held_slot` packet with the selected slot. It sends this packet also when the selected slot and
the stacks did not change. Each slot that changed reaches the client by INV-SYN-004 of
`inventory.md`. The order of the `set_held_slot` packet and of the slot packets is unspecified.

For example, a survival pick of stone finds stone in `P[20]`. The selected slot is 2, and the
suitable hotbar slot is 4. The vanilla server then sends `set_held_slot` 4, and a
`container_set_slot` packet of the container 0 for each of the menu indices 20 (empty) and 40 (the
stone).

Provenance: black_box_confirmed (E1: cases `s-main-match`, `s-hotbar-match`, `s-no-match`; E5).
Kind: semantic.

## 8. Experiments

| Experiment | Steps | Rules |
|------------|-------|-------|
| E1 | Run `run.sh OUT cases`. Each case resets the player Picker, runs its setup on the console, sends one pick request from a raw client and reads the packets back, then reads the inventory with `/data get entity`. `PICK_BLOCK_OP_LEVEL` sets the permission level of Picker, and `PICK_BLOCK_CASES` selects cases by the prefix of their id. | PCK-PKT-001, PCK-CHK-002, PCK-BLK-004, PCK-BLK-005, PCK-DAT-001 to PCK-DAT-004, PCK-ENT-001 to PCK-ENT-003, PCK-INV-001 to PCK-INV-004, PCK-SYN-001 |
| E2 | In E1, put a stone block or an armor stand at a known distance from the eye, and pick it from just inside and just outside the limit, in survival and creative mode (cases `r-…`). Inside the limit the item moves; outside the server sends nothing. | PCK-BLK-001, PCK-ENT-001 |
| E3 | Run `run.sh OUT blocks entities`. In creative mode, place each block of the registry, or summon each entity type without AI, then pick it with an empty inventory. Run `check.py blocks` and `check.py entities` on the output. | PCK-BLK-002, PCK-BLK-003, PCK-ENT-002 |
| E4 | Run `run.sh OUT block_entities block_entities_loot`. For each block with a block entity, merge a data compound with a custom name, a lock, items and the keys of the other types (or only a loot table), pick it with the include data flag in creative mode, and read the stack. Run `check.py block_entities` on each output. | PCK-DAT-002, PCK-DAT-003 |
| E5 | Run `vanilla.sh OUT`. The vanilla client PickProbe looks at the grass block in front of it and presses the pick key in creative, survival and spectator mode, with a grass block in `P[14]` for the last two. Decode the capture. The client sends `pick_item_from_block` with the flag false three times and no `set_carried_item`; the server answers each with `set_held_slot` and the slot packets. | PCK-PKT-001, PCK-PKT-002, PCK-SYN-001 |
| E6 | Run `run.sh OUT cases` with `PICK_BLOCK_CASES=v-`. Each case sets one block with a block entity and a data compound. The client picks it with the include data flag in creative mode. The case then reads the stack and the saved form with `/data get block`. Some cases hold a key or an element that the block entity refuses. | PCK-BLK-005, PCK-DAT-005 to PCK-DAT-013 |

## 9. Intentional deviations

### D1: A spectator gets no result

- **Rule**: PCK-CHK-001.
- **Reference**: the game handles the pick request of a spectator as a request in survival mode. It
  moves a matching stack from the main section into the hotbar and sends `set_held_slot` (E5 and
  case `sp-main-match` of E1). The inventory of a spectator is not on the screen.
- **Reason**: a spectator does not act on the world or on its inventory. A change that the player
  cannot see is a defect.
- **Visible to the client**: no, while the player is a spectator. After a change of the game mode,
  the hotbar shows the stacks where they were before the pick.
- **Bug reference**: `none`.
- **Test**: a differential test does not compare the reply to a pick request from a spectator.

## 10. Unresolved

No item.
