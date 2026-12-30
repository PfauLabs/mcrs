# Block entity data on the wire: behavioural specification

Version: see `assets/minecraft/version.json`.

This document states the wire form of the data of a block entity in two clientbound packets of the
PLAY state: `level_chunk_with_light` and `block_entity_data`. It states what a reader does with
each form, and which form the vanilla server writes. It also states the keys of the client data of
each block entity type, and the types that get `block_entity_data`.

## 0. Conventions

### 0.1 Terms

- **Server**, **client**, **vanilla server**, **vanilla client**, **clientbound**, **VarInt**: as
  `login.md`, section 0.1, defines them.
- **Network NBT**: as `item-stack.md`, section 0.1, defines it. The type byte of a Compound is
  `0a`.
- **End tag**: the single byte `00` in the place of a network NBT. It has no payload.
- **Block entity type id**: the numeric id of a block entity type in the registry
  `minecraft:block_entity_type`.
- **Saved data**: the compound of a block entity in the list `block_entities` of a save file
  (`persistence.md`, section "Block entities"). It has the keys `id`, `x`, `y`, `z`, the optional
  compound `components`, and the keys of its block entity type.
- **Client data**: the NBT compound that the server makes from a block entity for the clients.
  BES-KEY-001 states its keys. Client data can have no keys.
- **Chunk entry**: one element of the list of block entities in `level_chunk_with_light`.
- **Entry data**: the last field of a chunk entry.
- **Column**: the chunk column of a `level_chunk_with_light` packet. `cx` and `cz` are its
  coordinates.
- **Side text**, **message**: as `client-sign-text.md`, section 0.1, defines them. The keys
  `front_text` and `back_text` of a sign each hold one side text.
- **Default side text**: the default value of `front_text` and `back_text` in the table of
  BES-KEY-003.
- **Unknown key**: a key of a compound that the form of the compound does not have. BES-KEY-006
  states the forms.
- **Free compound**: a compound in which each key is valid. BES-KEY-006 lists the free compounds.
- **Update packet**: a `block_entity_data` packet that the server sends after a change at a
  position (`block-simulation.md`, SIM-SET-005).
- **Game master**: a player in creative mode with an operator level of 2 or higher.

### 0.2 Provenance

The labels of `registry.md`, section 0.3, apply. The kinds of rule are those of `README.md`,
section "Semantics, not accidents".

### 0.3 Artefacts cited

- `assets/mcrs/reports/registries.json`: the block entity type ids. The registry has 49 types.
- `assets/mcrs/reports/packets.json`: the packet ids. In the play clientbound table,
  `minecraft:block_entity_data` is 7 and `minecraft:level_chunk_with_light` is 47.

### 0.4 ID prefixes

| Prefix | Subject |
|--------|---------|
| `BES-NET` | the data of a block entity in a clientbound packet |
| `BES-KEY` | the keys of the client data |

### 0.5 Scope

In scope:

- the entry data of each chunk entry;
- the NBT field of `block_entity_data`;
- the keys of the client data of each block entity type;
- the block entity types that have an update packet.

Out of scope:

- the other fields of the two packets;
- the form of the value of each key. A key of the client data has the form of the same key in the
  saved data. BES-KEY-001 states the form of the two exceptions;
- the time at which the server sends `block_entity_data` (`block-simulation.md`, SIM-SET-005;
  `block-breaking.md`, BRK-REF-004);
- the entity data component of a stack. `item-stack.md`, STK-SHP-049, states its own form.

---

## 1. The chunk packet

### BES-NET-001: Chunk entry

- **Observer:** the vanilla client.
- **Behavior:** the list of block entities comes after the byte array of the sections in the chunk
  data of `level_chunk_with_light`. The light data comes after the list. The list is one VarInt
  with the number of chunk entries, then the chunk entries. A chunk entry has these fields, in this
  order:

| Field | Wire form | Value |
|-------|-----------|-------|
| packed xz | 1 byte | `(x & 15) << 4 \| (z & 15)`; `x` and `z` are the block coordinates |
| y | signed 16-bit integer, big-endian | the block coordinate `y` |
| type | VarInt | the block entity type id |
| entry data | one network NBT, or the end tag | BES-NET-002 and BES-NET-003 |

- **Position:** the reader adds `16 · cx` to the high 4 bits of packed xz. It adds `16 · cz` to
  the low 4 bits.
- **Entry data:** the entry data has one of two forms:
  - a network NBT with a Compound as its root tag;
  - the end tag, which means "no data".
- **Example:** `2c ff e8 01 00` is a chunk entry at the local `x` 2, the local `z` 12 and the `y`
  −24. The type id 1 is `minecraft:chest`. The entry data is the end tag.

Provenance: `source_suggested`. Kind: wire. Confidence: medium. Experiment E1 agrees.

### BES-NET-002: Reader of the entry data

- **Observer:** the vanilla client, and a user of the library that decodes the packet.
- **End tag:** the chunk entry has no data. This is not an error. The vanilla client loads no data
  into the block entity at the position.
- **Compound:** the chunk entry has data, also when the compound has no keys (`0a 00`). The vanilla
  client loads the compound into the block entity at the position, when that block entity has the
  type of the chunk entry. If not, it ignores the entry data.
- **Other root tag:** a root tag of another type is a decode error of the packet. A type byte that
  is not a tag type is also a decode error.
- **Limits:** the reader reads each entry data with its own limits. The limits are those of
  `item-stack.md`, STK-SHP-004: a depth of 512 levels and a quota of 2097152 bytes. An entry data
  past a limit is a decode error.

Provenance: `source_suggested`. Kind: wire. Confidence: medium.

### BES-NET-003: Writer of the entry data

- **Observer:** the vanilla client, through the bytes on the wire.
- **Entries:** the vanilla server writes one chunk entry for each block entity of the column. It
  also writes the chunk entry of a block entity with no data. The order of the chunk entries has
  the kind unspecified.
- **Content:** the entry data is the client data of the block entity (BES-KEY-001) at the time
  that the server writes the packet.
- **Form:** the server must write the end tag when the client data has no keys. The server must
  write the compound when the client data has one key or more. Thus the vanilla server never
  writes `0a 00` as entry data.
- **Types with client data:** only the types with a key in the column "Keys sent" of BES-KEY-001
  can have client data with keys. For each other type, the entry data is always the end tag.
  Examples: `minecraft:chest`, `minecraft:furnace`, `minecraft:copper_golem_statue`.
- **No keys:** the client data of a type with keys in BES-KEY-001 can also have no keys. An
  example is a `minecraft:brushable_block` that holds no item and has no hit direction. Its entry
  data is then the end tag.
- **Limits:** the server must not write entry data past the limits of BES-NET-002.
- **Kept entry:** the block of a kept entry (`persistence.md`, SAVE-CHUNK-001) can be a block with a
  block entity type. When no other entry gives that block a block entity, the server must write a
  chunk entry with the type of that block and the end tag. Thus the client gets the bytes of a block
  that has a block entity with no data. For each other kept entry, the server writes no chunk entry.
  A kept entry gives no `block_entity_data`. Section 5 records the reference.

Provenance: `source_suggested_black_box_confirmed`; `design` for the kept entry. Kind: wire,
unspecified for the order of the chunk entries, deviation for the kept entry. Confidence: high.
Experiment E1 agrees for `minecraft:chest` and `minecraft:mob_spawner`. Experiment E2 agrees for the
end tag of
`minecraft:creaking_heart`, `minecraft:conduit` and `minecraft:brushable_block` with no data.

---

## 2. The block entity data packet

### BES-NET-004: NBT of `block_entity_data`

- **Observer:** the vanilla client, and a user of the library that decodes the packet.
- **Wire form:** the last field of `block_entity_data` is one network NBT with a Compound as its
  root tag. The two forms of BES-NET-001 do not apply to this field. The end tag is not a valid
  value here.
- **Reader:** these inputs are a decode error of the packet:
  - the end tag;
  - a root tag of another type than Compound.

  A compound with no keys (`0a 00`) is valid. The vanilla client reads the field with a depth of
  512 levels and with no quota of bytes.
- **Writer:** the server must write the client data as a compound, also when it has no keys. The
  server must not write the end tag in this field. For example, the vanilla server sends
  `block_entity_data` for a `minecraft:copper_golem_statue`, and the field is then `0a 00`.

Provenance: `source_suggested_black_box_confirmed`. Kind: wire. Confidence: high. Experiment E2
agrees for the writer.

### BES-NET-005: Types with an update packet

- **Observer:** the vanilla client, through the bytes on the wire.
- **Behavior:** SIM-SET-005 sends "the data packet of that block entity, if it has one". A block
  entity has an update packet only when the column "Update packet" of BES-KEY-001 has "yes" for
  its type.
- **Content:** the NBT field of the update packet is the client data of the block entity
  (BES-KEY-001) at the time that the server writes the packet. Its form is that of BES-NET-004.
- **Other types:** the server must not send an update packet for a type with "no". Examples:
  `minecraft:chest`, `minecraft:piston`, `minecraft:command_block`.
- **Other packets:** BES-KEY-002 is the only `block_entity_data` that the server sends for a type
  with "no".

Provenance: `source_suggested_black_box_confirmed`, `source_suggested` for `minecraft:chest`,
`minecraft:piston` and the types of experiment E8.
Kind: wire. Confidence: high. Experiment E2 agrees for each type that it places. Its types with
"no" are `minecraft:barrel`, `minecraft:command_block`, `minecraft:furnace` and
`minecraft:potent_sulfur`. E2 does not place `minecraft:chest`, `minecraft:piston` or the types of
experiment E8.

### BES-NET-006: Value that does not decode in the client data

- **Observer:** a player, through the session, the text of a sign and the items that a block shows.
- **Input:** a chunk entry or a `block_entity_data` packet whose NBT is valid by BES-NET-002 or
  BES-NET-004. The value of one key does not decode. An example is a `CustomName` with a hover event
  of an unknown item.
- **Behavior:** the packet decodes, because the packet holds the entry data as NBT. The client reads
  the keys later, when it loads the block entity. The session stays, for the two packets.
- **Value:** the client keeps the readable part of the value, and drops the part that is not valid:
  - a text with an invalid optional field keeps its content and its other fields. Thus the
    `CustomName` of the example stays, with no hover event;
  - a stack with a component that is not valid loses only that component. A stack of an unknown item
    is lost, and the other stacks of its list stay;
  - a value with no readable part is lost. The block entity then acts as if the key is absent.
- **Sign:** BES-KEY-005 states the result for `front_text` and `back_text`, with the same readable
  text. One unreadable line gives the default side text.
- **Other data:** the other keys of the block entity stay. The other block entities and the blocks
  of the chunk also stay.
- **Server:** this rule does not permit the server to send such a value. BES-KEY-006 applies.
- **NBT that is not valid:** an error of the NBT itself is a decode error of the packet, and the
  client closes the session. BES-NET-002 and BES-NET-004 list these errors.

Provenance: `source_suggested`. TRN-CLS-001 of `translation-nbt.md` gives a run with an unknown item
in a `minecraft:decorated_pot`, where the session stays. Kind: semantic. Confidence: high.
Experiment E7.

---

## 3. The client data

### BES-KEY-001: Keys of the client data

- **Observer:** the vanilla client, through the bytes on the wire. A player, through the
  image of the block entity and the edit screens of the operator blocks.
- **Keys sent:** the client data of a block entity has only the keys in the column "Keys sent" of
  its type. A key is present only when its condition is true. A key with no condition is always
  present.
- **Keys never sent:** the server must not send another key of the saved data. The column "Keys
  never sent" names these keys. `id`, `x`, `y` and `z` are never sent. `components` is never sent,
  except for `minecraft:banner`.
- **Value:** each key that is sent has the value of the block entity at the time of the write. This
  is the value that the vanilla server writes for the key when it saves the block entity at that
  time. BES-KEY-003 states the value when the saved data does not have a key. BES-KEY-003 also
  states the keys whose value the load does not take from the saved data. `hit_direction` and
  `next_mob_spawns_at` are not in the saved data in all cases. The rows of their types state their
  form.
- **Example:** the saved data of a `minecraft:trial_spawner` names its configurations by key in
  `normal_config` and `ominous_config`. No synchronized registry holds these configurations, and
  the client data does not have these keys.

| Type | Keys sent, with the condition | Keys never sent | Update packet |
|------|-------------------------------|-----------------|---------------|
| `minecraft:furnace` | none | each key | no |
| `minecraft:chest` | none | each key | no |
| `minecraft:trapped_chest` | none | each key | no |
| `minecraft:ender_chest` | none | each key | no |
| `minecraft:jukebox` | none | each key | no |
| `minecraft:dispenser` | none | each key | no |
| `minecraft:dropper` | none | each key | no |
| `minecraft:sign` | `front_text`, `back_text`, `is_waxed`; `allow_op_features` when it is true | none | yes |
| `minecraft:hanging_sign` | as `minecraft:sign` | none | yes |
| `minecraft:mob_spawner` | `Delay`, `MinSpawnDelay`, `MaxSpawnDelay`, `SpawnCount`, `MaxNearbyEntities`, `RequiredPlayerRange`, `SpawnRange`; `SpawnData` when the saved data has it | `SpawnPotentials` | yes |
| `minecraft:creaking_heart` | `creaking` when the heart has a creaking | none | yes |
| `minecraft:piston` | `blockState`, `facing`, `progress`, `extending`, `source` | none | no |
| `minecraft:brewing_stand` | none | each key | no |
| `minecraft:enchanting_table` | none | each key | no |
| `minecraft:end_portal` | none | each key | no |
| `minecraft:beacon` | `Levels`; `primary_effect`, `secondary_effect` and `CustomName`, each when the saved data has it | `lock` | yes |
| `minecraft:skull` | `profile`, `note_block_sound` and `custom_name`, each when the saved data has it | none | yes |
| `minecraft:daylight_detector` | none | each key | no |
| `minecraft:hopper` | none | each key | no |
| `minecraft:comparator` | none | each key | no |
| `minecraft:banner` | `components`, also when it is a compound with no keys; `patterns` and `CustomName`, each when the saved data has it | none | yes |
| `minecraft:structure_block` | `name`, `author`, `metadata`, `posX`, `posY`, `posZ`, `sizeX`, `sizeY`, `sizeZ`, `rotation`, `mirror`, `mode`, `ignoreEntities`, `strict`, `powered`, `showair`, `showboundingbox`, `integrity`, `seed` | none | yes |
| `minecraft:end_gateway` | `Age`; `exit_portal` when the saved data has it; `ExactTeleport` when it is true | none | yes |
| `minecraft:command_block` | none (BES-KEY-002) | each key | no |
| `minecraft:shulker_box` | none | each key | no |
| `minecraft:conduit` | `Target` when the conduit has a target | none | yes |
| `minecraft:barrel` | none | each key | no |
| `minecraft:smoker` | none | each key | no |
| `minecraft:blast_furnace` | none | each key | no |
| `minecraft:lectern` | none | each key | no |
| `minecraft:bell` | none | each key | no |
| `minecraft:jigsaw` | `name`, `target`, `pool`, `final_state`, `joint`, `placement_priority`, `selection_priority` | none | yes |
| `minecraft:campfire` | `Items`, also when the list is empty | `CookingTimes`, `CookingTotalTimes` | yes |
| `minecraft:beehive` | none | each key | no |
| `minecraft:sculk_sensor` | none | each key | no |
| `minecraft:calibrated_sculk_sensor` | none | each key | no |
| `minecraft:sculk_catalyst` | none | each key | no |
| `minecraft:sculk_shrieker` | none | each key | no |
| `minecraft:chiseled_bookshelf` | none | each key | no |
| `minecraft:shelf` | `Items`, also when the list is empty; `align_items_to_bottom` | none | yes |
| `minecraft:brushable_block` | `hit_direction` when the block entity has a hit direction (BES-KEY-004): a Byte, 0 down, 1 up, 2 north, 3 south, 4 west, 5 east; `item` when the item is not empty | `LootTable`, `LootTableSeed` | yes |
| `minecraft:decorated_pot` | `sherds` and `item`, each when the saved data has it | `LootTable`, `LootTableSeed` | yes |
| `minecraft:crafter` | none | each key | no |
| `minecraft:trial_spawner` | `next_mob_spawns_at` when the block state has `trial_spawner_state=active`: a Long, the game time of the next spawn, also when its value is 0; `spawn_data` when the saved data has it | `normal_config`, `ominous_config`, `target_cooldown_length`, `required_player_range`, `registered_players`, `current_mobs`, `cooldown_ends_at`, `total_mobs_spawned`, `ejecting_loot_table`; `next_mob_spawns_at` in each other state | yes |
| `minecraft:vault` | `shared_data` | `config`, `server_data` | yes |
| `minecraft:test_block` | `mode`, `message`, `powered` | none | yes |
| `minecraft:test_instance_block` | `data`; `errors` when the saved data has it | none | yes |
| `minecraft:copper_golem_statue` | none | each key | yes |
| `minecraft:potent_sulfur` | none | each key | no |

- **Each key:** "each key" in the column "Keys never sent" means each key of the saved data.
- **Complete table:** the table has each of the 49 block entity types of the registry. Each type with
  "none" in the column "Keys sent" has client data with no keys, in each state of the block.
- **Hidden data:** for a type with "none", these two packets never carry a command, a loot table, a
  seed, a stack, a name or a lock. The only exception is the packet of BES-KEY-002, which a use by a
  game master causes. The stacks of a container reach a client only through the menu that the player
  opens.
- **Whole value:** a key that is sent carries its whole value, without the unknown keys
  (BES-KEY-006). For example, `shared_data` of a `minecraft:vault` has each known key that the
  same key has in the saved data.
- **Deviation:** the server must not send `LootTable` and `LootTableSeed` of a
  `minecraft:decorated_pot`. The server must not send `lock` of a `minecraft:beacon`. The vanilla
  server sends them (section 5).

Provenance: `source_suggested_black_box_confirmed`; `design` for `LootTable` and `LootTableSeed`
of `minecraft:decorated_pot` and `lock` of `minecraft:beacon` (section 5); `source_suggested` for
the keys `Target` and `creaking`, and for the types of experiment E8. Kind: wire, deviation for the
three keys of section 5. Confidence: high, medium for the `source_suggested` parts. Experiment E1
agrees for `minecraft:chest` and `minecraft:mob_spawner`. Experiment E6 agrees for
`minecraft:piston`. Experiment E2 agrees for each other type and key, except the types of experiment
E8.

### BES-KEY-002: Data of a command block for its edit screen

- **Observer:** the vanilla client of a game master, through the edit screen of a command block.
- **Input:** a game master uses a block with a block entity of the type `minecraft:command_block`.
  This applies to a command block, a chain command block and a repeating command block.
- **Behavior:** the server sends one `block_entity_data` to that player only. Its NBT field has
  the keys of the list below and no other key of the saved data. BES-KEY-006 applies to the value of
  each key. The form is that of BES-NET-004. The vanilla client then opens the edit screen with these
  values.
- **Keys:** the field has these keys:
  - `Command`, `SuccessCount`, `TrackOutput`, `UpdateLastExecution`, `powered`, `conditionMet`
    and `auto`, always;
  - `CustomName`, when the saved data has it;
  - `LastOutput`, when `TrackOutput` is true and the saved data has it;
  - `LastExecution`, when `UpdateLastExecution` is true and the saved data has it.
- **Key that the saved data does not have:** BES-KEY-003 states the value of each key that is always
  sent. Thus `auto` is `0b`, and `TrackOutput` and `UpdateLastExecution` are true.
- **Other players:** a player that is not a game master gets no `block_entity_data` from the use.

Provenance: `source_suggested_black_box_confirmed`. Kind: wire. Confidence: high. Experiment E3
agrees for each key.

### BES-KEY-003: Value of a key that the saved data does not have

- **Observer:** the vanilla client, through the bytes on the wire. A player, through the text of
  a sign and the edit screens of the operator blocks.
- **Behavior:** a key of BES-KEY-001 or BES-KEY-002 with no condition is always sent. When the saved
  data does not have the key, the server sends the default value of the table below. The server must
  not omit the key.
- **Wrong type:** a key with a value of a different tag type counts as a key that the saved data
  does not have. A numeric tag of a different width counts as a value of the correct type.
- **Invalid part of a value:** BES-KEY-005 states the result for `front_text` and `back_text`.
- **Width:** the client data has each numeric key in the width of its default value in the table.
  The suffix `b` is a Byte, `s` a Short, `L` a Long and `f` a Float. A value with no suffix is an
  Int. The width never depends on the saved data. A Boolean key is a Byte, `0b` or `1b`.
- **Conversion of a width:** the load converts a numeric tag to the load width of the key. The
  load width is the width of the table, except for these keys of `minecraft:mob_spawner`:
  `MinSpawnDelay`, `MaxSpawnDelay`, `SpawnCount`, `MaxNearbyEntities`, `RequiredPlayerRange` and
  `SpawnRange`. Their load width is Int. The rules of the conversion are:
  - an integer tag to an integer width: the low bits of the two's complement value. Example: the
    Int 70000 as a Short is 4464.
  - a Float or a Double tag to an integer width: the value rounds down. Then the result is limited
    to the range of the width. Not a number gives 0.
  - a tag to a Float: the nearest Float.
  - a Boolean key: the load converts the tag to a Byte by the rules above. The value is true when
    that Byte is not 0. Example: the Int 256 gives `0b`, and the Float 2.5 gives `1b`. BES-KEY-005
    states the rule for `has_glowing_text` in a side text.
- **Write of a spawner key:** a key of `minecraft:mob_spawner` with the load width Int is written
  as a Short, with the low 16 bits of the Int. Example: `MinSpawnDelay:40000.7f` gives the Int
  40000 and then `MinSpawnDelay:-25536s`.
- **Order:** the conversion comes before the clamp of a structure block. Example: `posX:47.9f`
  gives `posX:47`, and `sizeX:-0.5f` gives -1 and then `sizeX:0`.
- **Example:** the saved data of a sign is `{id:"minecraft:sign"}`. The client data is
  `{front_text:{has_glowing_text:0b,color:"black",messages:["","","",""]},back_text:{has_glowing_text:0b,color:"black",messages:["","","",""]},is_waxed:0b}`.

| Type | Key | Default value |
|------|-----|---------------|
| `minecraft:sign`, `minecraft:hanging_sign` | `front_text`, `back_text` | `{has_glowing_text:0b,color:"black",messages:["","","",""]}` |
| `minecraft:sign`, `minecraft:hanging_sign` | `is_waxed` | `0b` |
| `minecraft:mob_spawner` | `Delay` | `20s` |
| `minecraft:mob_spawner` | `MinSpawnDelay`, `MaxSpawnDelay` | `200s`, `800s` |
| `minecraft:mob_spawner` | `SpawnCount`, `MaxNearbyEntities` | `4s`, `6s` |
| `minecraft:mob_spawner` | `RequiredPlayerRange`, `SpawnRange` | `16s`, `4s` |
| `minecraft:piston` | `blockState` | `"minecraft:air"` |
| `minecraft:piston` | `facing`, `progress`, `extending`, `source` | `0b`, `0.0f`, `0b`, `0b` |
| `minecraft:structure_block` | `name`, `author`, `metadata` | `""` each |
| `minecraft:structure_block` | `posX`, `posY`, `posZ` | `0`, `1`, `0` |
| `minecraft:structure_block` | `sizeX`, `sizeY`, `sizeZ` | `0` each |
| `minecraft:structure_block` | `rotation`, `mirror`, `mode` | `"NONE"`, `"NONE"`, `"DATA"` |
| `minecraft:structure_block` | `ignoreEntities`, `strict`, `powered` | `1b`, `0b`, `0b` |
| `minecraft:structure_block` | `showair`, `showboundingbox` | `0b`, `1b` |
| `minecraft:structure_block` | `integrity`, `seed` | `1.0f`, `0L` |
| `minecraft:beacon` | `Levels` | `0` |
| `minecraft:end_gateway` | `Age` | `0L` at the load |
| `minecraft:jigsaw` | `name`, `target`, `pool` | `"minecraft:empty"` each |
| `minecraft:jigsaw` | `final_state` | `"minecraft:air"` |
| `minecraft:jigsaw` | `joint` | `"rollable"` when the front of the block faces up or down, else `"aligned"` |
| `minecraft:jigsaw` | `placement_priority`, `selection_priority` | `0` each |
| `minecraft:campfire`, `minecraft:shelf` | `Items` | `[]` |
| `minecraft:shelf` | `align_items_to_bottom` | `0b` |
| `minecraft:vault` | `shared_data` | `{}` |
| `minecraft:test_block` | `mode`, `message`, `powered` | `"fail"`, `""`, `0b` |
| `minecraft:test_instance_block` | `data` | `{size:[I;0,0,0],ignore_entities:0b,rotation:"none",status:"cleared"}` |
| `minecraft:banner` | `components` | `{}` |
| `minecraft:command_block` | `Command`, `SuccessCount` | `""`, `0` |
| `minecraft:command_block` | `TrackOutput`, `UpdateLastExecution` | `1b`, `1b` |
| `minecraft:command_block` | `powered`, `conditionMet`, `auto` | `0b`, `0b`, `0b` |

- **Values that the load changes:** the server sends the value of the block entity, not the value
  in the saved data. For these keys the two values can be different:
  - `Levels` of `minecraft:beacon`: the load does not read this key and does not change the
    value. A new beacon has the value 0. The server sets the value to the count of complete
    pyramid layers, 0 to 4, at each game tick where the game time is a multiple of 80 and the
    beam of the beacon has at least one section.
  - A beacon from a chunk that the server loads from the save is a new block entity. Its
    `Levels` is thus 0 until the first such game tick after the load. The chunk packet of that
    time has `Levels:0`. The change of `Levels` sends no `block_entity_data`. The vanilla client
    finds the value by the same rule.
  - `posX`, `posY` and `posZ` of `minecraft:structure_block`: the server clamps each value to the
    range -48 to 48. `sizeX`, `sizeY` and `sizeZ`: the server clamps each value to the range 0 to
    48. For example, `posX:100` becomes `posX:48`, and `sizeY:-5` becomes `sizeY:0`.
  - `name` of `minecraft:structure_block`: a value that is a resource location is sent with its
    namespace. A value that is not a resource location becomes `""`.
  - `Age` of `minecraft:end_gateway`: the value increases by 1 at each game tick of the gateway.
  - `rotation`, `mirror` and `mode` of `minecraft:structure_block`: a value that is not a name of
    the type becomes the default value. The names are in upper case, and the comparison is exact.
    A name in lower case, for example `"save"`, is thus not a name of the type.

| Key | Names |
|-----|-------|
| `mode` | `"SAVE"`, `"LOAD"`, `"CORNER"`, `"DATA"` |
| `rotation` | `"NONE"`, `"CLOCKWISE_90"`, `"CLOCKWISE_180"`, `"COUNTERCLOCKWISE_90"` |
| `mirror` | `"NONE"`, `"LEFT_RIGHT"`, `"FRONT_BACK"` |

- **Block entity with no load:** a block that the server places with no saved data gets a block
  entity with the table values. Three keys are different:
  - `joint` of `minecraft:jigsaw` is `"rollable"` for each orientation;
  - `auto` of `minecraft:command_block` is `1b` for a chain command block. A chain command block
    with saved data that has no `auto` has `0b`;
  - `mode` of `minecraft:structure_block` and `minecraft:test_block` is the property `mode` of the
    block state. Example: a `minecraft:structure_block` with its default state has `mode:"LOAD"`.
- **Default of a block entity that exists:** a load into a `minecraft:vault` or a
  `minecraft:test_instance_block` that exists keeps its `shared_data` or `data` when the saved data
  does not have the key. The table value applies to a new block entity. `Levels` of a
  `minecraft:beacon` follows the same rule, for each saved data.

Provenance: `source_suggested_black_box_confirmed`; `source_suggested` for `facing`,
`progress`, `extending` and `source` of `minecraft:piston`, a block entity that exists, the
condition of the beam and the vanilla client of a beacon. Kind: semantic. Confidence: high, medium
for the `source_suggested` parts. Experiment E6 agrees for `blockState` and for
`minecraft:command_block`. `tools/vanilla-server/experiments/block-entity-invalid/jigsaw.jsonl`
agrees for `mode` of a `minecraft:structure_block` with no load. The same rule for
`minecraft:test_block` is `source_suggested`. Experiment E4 agrees for
each other row, for the wrong type, for the widths, for the conversions, for the names and for the
other values that the load changes.

### BES-KEY-004: Hit direction of a brushable block

- **Observer:** the vanilla client, through the bytes on the wire and the image of the item in
  the block.
- **Definition:** the hit direction is a value of the block entity, a face of the block or none.
  It is not a key of the saved data that the vanilla server writes.
- **Start:** a brush hits the block. When the hit direction is none, the hit direction becomes the
  face that the brush hit. When the hit direction is a face, it does not change.
- **Hit during the cool-down:** a hit in the 10 game ticks after a hit that counted adds no
  brush count. It sets the hit direction by the rule "Start".
- **Decay:** when 40 game ticks pass after the last hit, the brush count decreases by 2. Then it
  decreases by 2 each 4 game ticks, to 0. The server checks the brush count each 2 game ticks while
  it is more than 0.
- **End:** when a check finds the brush count 0, the hit direction becomes none.
- **Value:** the hit direction is a face or none. The block entity never holds another value, and
  it holds no number.
- **Load:** when the saved data has `hit_direction` as a numeric tag with an integer value from 0
  to 5, the hit direction becomes that face. The width of the tag has no effect. When the saved
  data does not have the key, or the tag is not numeric, the hit direction is none.
- **Save:** the saved data has no `hit_direction`. Thus a block entity from the save always starts
  with none.
- **Client data:** `hit_direction` is sent only when the hit direction is a face. The value is
  the Byte of BES-KEY-001 for that face. It is never an Int.

Provenance: `source_suggested_black_box_confirmed` for the load and the client data;
`source_suggested` for the start, the cool-down, the decay and the end. Kind: semantic.
Confidence: high, medium for the `source_suggested` parts. Experiment E2 agrees for a saved
`hit_direction:1`. A numeric value out of the range 0 to 5 is unspecified, but its result is a
face or none. Only a command or a file from another program can give such a value, because the
vanilla server never writes the key to the save.

### BES-KEY-005: Side text with an invalid field

- **Observer:** a player, through the text of the sign. The vanilla client, through the bytes on the
  wire. A save file, through the fields of the next save.
- **Input:** the saved data of a `minecraft:sign` or a `minecraft:hanging_sign`. A field of
  `front_text` or `back_text` is not valid. STK-SHP-071 of `item-stack.md` states the valid fields.
- **Behavior:** the load does not refuse the sign. It repairs the side text by the table below. When
  more than one field is not valid, each row applies to its field. The default side text has
  priority.

| Field | Invalid value | Result |
|-------|---------------|--------|
| `color` | a string that is not one of the 16 names of STK-SHP-048, or a tag that is not a String | `color` is `"black"`; each other field stays |
| `has_glowing_text` | a tag that is not numeric | `has_glowing_text` is `0b`; each other field stays |
| `filtered_messages` | a value that is not a list of exactly 4 valid texts | the filtered messages are equal to `messages`; each other field stays |
| `messages` | no key, a tag that is not a List, or a list with less than 4 readable texts | the side text is the default side text |
| `messages` | a list with more than 4 texts, of which 4 or more are readable | the first 4 readable texts; each other field stays |

- **Name of a colour:** the comparison is exact. Thus `"BLUE"` gives `"black"`.
- **Number of the glowing flag:** each numeric tag is a valid `has_glowing_text`. The flag is `0b`
  when the number is 0, and `1b` for each other number. The load does not convert the tag to a Byte
  first, so the Boolean rule of BES-KEY-003 does not apply. Examples: the Int 256 and the Double 0.5
  give `1b`.
- **Readable text:** a readable text is a valid text, or a map with valid content and an invalid
  optional field. The load drops the invalid optional field and keeps each other field of the map.
  An optional field is a style field, for example `color`, `bold`, `font` or `click_event`. When an
  element of `extra` is not valid, the load drops that element only. Example:
  `{text:"a",bold:1b,color:"nope"}` gives `{text:"a",bold:1b}`.
- **Filtered messages:** the load does not repair a text of `filtered_messages`. One text that is
  not valid makes the full list invalid. This applies also to a readable text with an invalid
  optional field, for example `{text:"w",color:"nope"}`.
- **Dialog that does not decode:** a click event with such a dialog is not an invalid field of this
  rule, in `messages` and in `filtered_messages`. The saved side text keeps it. BES-KEY-006 states
  its client data.
- **Unreadable text:** a text with no valid content is not readable. Examples: the Int `5`, and the
  map `{bold:1b}`. One such text in a list of 4 thus gives the default side text.
- **Other side:** an invalid field of one side text does not change the other side text. It also does
  not change `is_waxed`.
- **Client data and save:** the client data has the repaired side text. The next save writes the same
  value. It does not write the invalid value.
- **Source of the saved data:** the result is the same for a save file, for a structure template and
  for the data of a `setblock` command.
- **Example:** `front_text` is `{messages:["a","b","c","d"],color:"blurp",has_glowing_text:1b}`. The
  client data and the next save have
  `front_text:{messages:["a","b","c","d"],color:"black",has_glowing_text:1b}`.

Provenance: `source_suggested_black_box_confirmed`
(`tools/vanilla-server/experiments/sign-invalid-side/record.jsonl`). Kind: semantic. Confidence:
high. Experiment E5 agrees for each row of the table and for each example, with `setblock` and with a
structure template. For the save file, it agrees for an unknown `color` in each of the two sides.
STK-SAV-006 and deviation D23 of `item-stack.md` state the result for the components of a stack.

### BES-KEY-006: Unknown key inside a value

- **Observer:** a modified client or another reader of the packets, through the bytes on the wire. A
  server owner, through a save file.
- **Input:** a value that BES-KEY-001 or BES-KEY-002 sends. The value is a compound, a list or a
  text, and it has an unknown key at some depth.
- **Client data:** the server must not send an unknown key, at each depth of the value. Each known
  key stays. This applies to the entry data of a chunk entry, to the update packet and to the packet
  of BES-KEY-002.
- **Free compound:** the server sends each key of a free compound without a change.
- **Forms:** the table gives the form of each value that can hold a compound. The other keys of
  BES-KEY-001 hold a number, a string or an array of numbers.

| Type | Key | Form of the value |
|------|-----|-------------------|
| `minecraft:sign`, `minecraft:hanging_sign` | `front_text`, `back_text` | a side text: `messages`, `filtered_messages`, `color` and `has_glowing_text` (STK-SHP-071). Each message is a text |
| `minecraft:mob_spawner` | `SpawnData` | spawn data |
| `minecraft:trial_spawner` | `spawn_data` | spawn data |
| `minecraft:piston` | `blockState` | a block state: the string or the compound of a palette entry of `block_states` (SAVE-CHUNK-001). The bullet Block state states each other value |
| `minecraft:beacon`, `minecraft:banner` | `CustomName` | a text |
| `minecraft:skull` | `custom_name` | a text |
| `minecraft:skull` | `profile` | the saved form of `minecraft:profile` (STK-SHP-023) |
| `minecraft:banner` | `patterns` | the saved form of `minecraft:banner_patterns` (STK-SHP-059) |
| `minecraft:banner` | `components` | a map from the id of a component type to the saved form of that component |
| `minecraft:campfire`, `minecraft:shelf` | `Items` | a list; each element is a saved stack with slot (STK-SAV-010). BES-KEY-007 states the slots |
| `minecraft:brushable_block`, `minecraft:decorated_pot` | `item` | a saved stack |
| `minecraft:decorated_pot` | `sherds` | the saved form of `minecraft:pot_decorations` |
| `minecraft:vault` | `shared_data` | `display_item`, a saved stack; `connected_players`; `connected_particles_range` |
| `minecraft:test_instance_block` | `data` | `test`, `size`, `rotation`, `ignore_entities`, `status`; `error_message`, a text |
| `minecraft:test_instance_block` | `errors` | a list; each element has `pos`, and `text`, a text |
| `minecraft:command_block` | `LastOutput` | a text |

- **Text:** `text-component.md` states the keys of a text (TXT-SAV-003, TXT-SAV-006). A text can
  hold other texts, for example in `extra`, `with` and `hover_event`. The rule applies to each of
  them.
- **Dialog in a text:** the `dialog` of a click event `show_dialog` can be a map (TXT-CLK-004).
  `dialog.md`, sections 1 to 4, states its keys. The server must not send an unknown key of that
  map, at each depth: in the dialog, its body, its inputs, its buttons, its actions, its texts and
  each inner dialog.
- **Depth of nested events:** a `show_item` hover event and a `show_dialog` click event with a map
  each open one level. The server must not send more than 16 levels, one inside the other, in one
  text. When a text has more, the server removes events from the client data to keep this limit. The
  number of events that it removes is unspecified. The text stays, and the saved data keeps each
  event.
- **Dialog that does not decode:** such a map has a value that is not valid, or it has no value at a
  necessary key, at some depth. Examples: an unknown `type`, no `title`, and `pause:"x"`. The server
  must remove the click event from the client data. The text and each other field of it stay. The
  saved data keeps the click event without a change. An unknown key does not make a dialog invalid.
  Section 5 records the reference.
- **Spawn data:** the keys are `entity`, `custom_spawn_rules` and `equipment`.
  - `entity` is a free compound.
  - `custom_spawn_rules` has `block_light_limit` and `sky_light_limit`. Each limit is a number, a
    list of 2 numbers, or a map with `min_inclusive` and `max_inclusive`.
  - `equipment` has `loot_table` and `slot_drop_chances`. `slot_drop_chances` is a number, or a map
    from the name of an equipment slot to a number.
- **Free compounds:** these compounds are free, at each depth of the value:
  - `entity` of spawn data;
  - the components `minecraft:custom_data` and `minecraft:bucket_entity_data` (STK-SHP-043);
  - the components `minecraft:entity_data` and `minecraft:block_entity_data` (STK-SHP-049);
  - `payload` of a click event (TXT-CLK-005), and of an action `minecraft:custom` of a dialog;
  - `additions` of an action `minecraft:dynamic/custom` of a dialog (DLG-ACT-004).
- **Unknown component type:** in a component patch or in `components`, the id of a component type
  that is not in the registry is an unknown key. The other components stay. One exception exists:
  a `display_item` with such an id is absent from the client data.
- **Unknown property:** a key of `properties` that is not a property of the block is an unknown
  key.
- **Block state:** the table states the `blockState` that the server reads from each saved value.
  The client data has the string for the default state of a block. For each other state, it has the
  compound with `id` and with each property of the block. No value of `blockState` makes a kept
  entry.

  | Saved `blockState` | Block state |
  |--------------------|-------------|
  | the string is the id of a block | the default state of that block |
  | the compound has the `id` of a block, and `properties` is absent or is not a compound | the default state of that block |
  | a property is absent, has a value that is not valid, or is not a String | that property has its value of the default state, and each other property stays |
  | the compound has an unknown property | the property has no effect, and each other property stays |
  | the id names no block, or is not a valid name | `minecraft:air` |
  | the string has properties, for example `"minecraft:oak_stairs[facing=east]"` | `minecraft:air` |
  | the compound has no `id`, or an `id` that is not a String | `minecraft:air` |
  | the value is absent, or is not a String and not a compound | `minecraft:air` |

  An id with no namespace has the namespace `minecraft`.
- **Invalid value:** the server must not send a value that is not valid for its form. The key then
  counts as a key that the saved data does not have (BES-KEY-003). In these cases, only a part of the
  value is absent, and the other parts stay:
  - an element of a list that is not valid;
  - a property of `blockState` that is not valid;
  - a stack of `sherds` that is not valid;
  - a limit of `custom_spawn_rules`, or `equipment`, that is not valid;
  - an entry of a component patch that is not valid (STK-SAV-006);
  - an optional field of a readable text that is not valid (BES-KEY-005);
  - a click event with a dialog that does not decode.

  BES-KEY-005 states the result for a side text.
- **World:** an invalid value does not remove the block entity from the world, and its other keys
  are sent. `persistence.md`, SAVE-CHUNK-001, states the save of such a value and the case of a kept
  entry. Example: a skull with an invalid `profile` and a valid `custom_name` sends only
  `custom_name`.
- **Private data:** the client data never holds these parts of the saved data:
  - an unknown key, at each depth;
  - a key that BES-KEY-001 does not send;
  - `components` of a type other than `minecraft:banner`.

  A server owner can keep private data there. A free compound that BES-KEY-001 sends is not a place
  for private data.
- **Save:** this rule changes only the bytes to a client. The server must keep the unknown keys in the
  saved data, and the next save has them (SAVE-CHUNK-001, section 5).
- **Example:** the saved data of a sign has
  `front_text:{messages:["a","","",""],color:"red",has_glowing_text:0b,secret:1}`. The client data
  has `front_text:{messages:["a","","",""],color:"red",has_glowing_text:0b}`. The next save has
  `secret:1`.
- **Example:** the saved data of a shelf has
  `Items:[{Slot:0b,id:"minecraft:apple",count:1,secret:1,components:{"minecraft:custom_data":{a:1}}}]`.
  The client data has
  `Items:[{Slot:0b,id:"minecraft:apple",count:1,components:{"minecraft:custom_data":{a:1}}}]`.
- **Example:** the saved data of a piston has
  `blockState:{id:"minecraft:oak_stairs",properties:{facing:"up",half:"top",secret:"x"}}`. The
  client data has the `id` and
  `properties:{facing:"north",half:"top",shape:"straight",waterlogged:"false"}`. The next save has
  the saved value without a change.
- **Example:** a message of a sign is
  `{text:"t",bold:1b,click_event:{action:"show_dialog",dialog:{type:"mcrs:secret"}}}`.
  The client data has `{text:"t",bold:1b}`. The next save has the full message.

Provenance: `source_suggested_black_box_confirmed`
(`tools/vanilla-server/experiments/block-entity-nested-keys/record.jsonl`); `design` for the bullets
Private data, Save, Depth of nested events and Dialog that does not decode; `source_suggested` for the packet of
BES-KEY-002, for `minecraft:hanging_sign`, and for the components `minecraft:bucket_entity_data`,
`minecraft:entity_data` and `minecraft:block_entity_data`. Kind: wire, deviation for the save.
Confidence: high, medium for the `source_suggested` parts. Experiment E6 agrees for each other row
of the table of the forms. Experiment E10 agrees for each row of the table of the block states
(`tools/vanilla-server/experiments/block-entity-invalid/entries.jsonl`).

### BES-KEY-007: Slots of `Items`

- **Observer:** the vanilla client, through the bytes on the wire. A player, through the stacks on a
  campfire or a shelf. A server owner, through a save file.
- **Input:** the key `Items` of a `minecraft:campfire` or a `minecraft:shelf`. A campfire has the
  slots 0 to 3. A shelf has the slots 0 to 2.
- **Read:** STK-SAV-010 states the slot of each element. The type of a numeric tag does not matter.
- **Client data:** `Items` has one element for each slot that holds a stack, and no other element.
  `Slot` is always a Byte tag, also when the saved data has another numeric type or no `Slot`.
- **Save:** the next save has the list as it is written, also with an element that gives no stack.
  When the server changes the value of `Items`, the save has the elements of the client data.

| `Items` in the saved data | `Items` in the client data |
|---------------------------|----------------------------|
| one stack with `Slot` `1b`, `1s`, `1`, `1L`, `1.0f`, `1.0d`, `1.75f` or `1.75d` | the stack with `Slot:1b` |
| one stack with `Slot:-0.5d` | the stack with `Slot:0b` |
| one stack with no `Slot` | the stack with `Slot:0b` |
| one stack with `Slot:"1"` | the stack with `Slot:0b` |
| one stack with a slot after the last slot: `4b` for a campfire, `3b` for a shelf, or `200` for each | `[]` |
| one stack with `Slot:-1b` or `Slot:-1` | `[]` |
| one stack with `Slot:257` or `Slot:-255` | `[]` (deviation D24 of `item-stack.md`) |
| a stack with `Slot:100`, then a stack with `Slot:1` | the second stack with `Slot:1b` |
| two stacks with one slot, also with two numeric types | the later stack |
| two stacks with no `Slot` | the later stack with `Slot:0b` |

Provenance: `black_box_confirmed`
(`tools/vanilla-server/experiments/block-entity-invalid/slots.jsonl`); `design` for the bullet Save
and for the row with `Slot:257`. Kind: wire, deviation for the save and for that row. Confidence:
high. Experiment E9 agrees for each other row, with `setblock` and with a save file.

---

## 4. Experiments

Use a vanilla server of the game version of `assets/minecraft/version.json`. For E1, set
`network-compression-threshold=-1` and connect one scripted client. For E2 and E3, the script
starts the server, the frame tee of `tools/mcrs_minecraft_client_recorder` and the vanilla client.
For E5, E6, E9 and E10, the script starts the server and a scripted client.

| Experiment | Steps | Rule |
|------------|-------|------|
| E1 | Load a column that holds two chests and one spawner. Read its `level_chunk_with_light` packet. Result: the list has three chunk entries. The entry data of each `minecraft:chest` entry is the end tag. The entry data of the `minecraft:mob_spawner` entry is a compound. | BES-NET-001, BES-NET-003 |
| E2 | Run `tools/vanilla-server/experiments/block-entity-client-data/run.sh`. It places each block of `blocks.txt` near the player and in a column out of view. Then the player goes to that column. Decode the capture with `decode.py` in the same directory. Compare each client data with the output of `data get block` in the server log. Result: each client data has the keys of BES-KEY-001 and no other key, except the keys of section 5. A plain banner has `components` with no keys. An empty campfire and an empty shelf have `Items` with no elements. An active trial spawner sends `next_mob_spawns_at` with the value 0. A barrel, a furnace, a command block and a potent sulfur get no `block_entity_data`. | BES-NET-005, BES-KEY-001 |
| E3 | In E2, the player is a game master and uses a command block. Result: the player gets one `block_entity_data` with `Command`, `SuccessCount`, `TrackOutput`, `UpdateLastExecution`, `powered`, `conditionMet`, `auto`, `CustomName`, `LastOutput` and `LastExecution`. The NBT has no `id`, `x`, `y`, `z` and `components`. The chunk entry of a command block has the end tag. | BES-KEY-002 |
| E4 | Run `make_commands.py` of `tools/vanilla-server/experiments/block-entity-client-data/` on `defaults.txt` in the same directory. Send the commands to the console of the vanilla server. No client is necessary. Read the output of each `data get block` in the server log. Result: each key of the table of BES-KEY-003 has its default value. A `minecraft:beacon` placed with `Levels:3` has `Levels:0`. A structure block placed with `posX:100,sizeY:-5` has `posX:48` and `sizeY:0`. A jigsaw that faces up has `joint:"rollable"`, and a jigsaw with a horizontal front has `joint:"aligned"`. A jigsaw placed with no NBT has `joint:"rollable"`. The `Age` of the end gateway is more than 0. A spawner placed with `Delay:"x",SpawnCount:7b` has `Delay:20s` and `SpawnCount:7s`. A structure block placed with `name:"foo",rotation:"bogus",mode:"bogus"` has `name:"minecraft:foo"`, `rotation:"NONE"` and `mode:"DATA"`. A structure block placed with `name:"Not A Name"` has `name:""`. The structure blocks with `mode` `"SAVE"`, `"LOAD"` and `"CORNER"` keep the mode, and `mode:"save"` gives `mode:"DATA"`. Each name of `rotation` and `mirror` stays. `posX:47.9f,sizeX:-0.5f,integrity:1,seed:5` gives `posX:47`, `sizeX:0`, `integrity:1.0f` and `seed:5L`. `posY:3.0d,seed:2.5f` gives `posY:3` and `seed:2L`. A spawner placed with `Delay:70000,MinSpawnDelay:40000.7f,MaxSpawnDelay:70000L,SpawnCount:3.9f,SpawnRange:-2.5f` has `Delay:4464s`, `MinSpawnDelay:-25536s`, `MaxSpawnDelay:4464s`, `SpawnCount:3s` and `SpawnRange:-3s`. A sign with `is_waxed:256` has `is_waxed:0b`, and a sign with `is_waxed:2.5f` has `is_waxed:1b`. A jigsaw with `placement_priority:3.9f,selection_priority:5000000000L` has `placement_priority:3` and `selection_priority:705032704`. | BES-KEY-003 |
| E5 | Run `tools/vanilla-server/experiments/sign-invalid-side/run.py` with the path of an output file. It places signs with an invalid front text with `setblock` and from a structure template. It places chests that hold a sign stack with the same value in `minecraft:sign_text_front`. Then it stops the server, changes a colour to an unknown name in the region file and starts the server again. A row of the output holds the client data from the chunk packet and the data from the next save. Result: `record.jsonl` in the same directory. Each side text has the value of BES-KEY-005. The client data and the save are equal. The back text and `is_waxed` do not change. | BES-KEY-005 |
| E6 | Run `tools/vanilla-server/experiments/block-entity-nested-keys/nested.py` with the path of an output file. It places one block entity of each type of BES-KEY-006 with an unknown key at each depth, and block entities with an invalid value. It also places a sign with an inline dialog, and command blocks with and without data. A piston moves one block, and `tick freeze` keeps the two moving blocks. Then the script stops the server, renames known keys in the region file to unknown keys and starts the server again. A row of the output holds the client data, the data of the next save and the paths of the unknown keys in each of them. Result: `record.jsonl` in the same directory. The client data and the next save have an unknown key only in a free compound. The unknown keys of the first level are also absent from the next save. | BES-KEY-006, BES-KEY-001, BES-KEY-002, BES-KEY-003 |
| E7 | Put a relay between the vanilla server and the vanilla client. In a chunk entry and in a `block_entity_data` packet, replace the `CustomName` of a `minecraft:banner`, one line of a sign and one of two stacks of a campfire. For each text, use a text with a hover event of an unknown item, and then the map `{bold:1b}`. For the stack, use an unknown item. Expected: the session stays in each case. The sign shows each line for the first text, and four empty lines for the second value. The campfire shows the other stack. | BES-NET-006 |
| E8 | This experiment did not run. Do the steps of E2 with these 23 types: `minecraft:trapped_chest`, `minecraft:ender_chest`, `minecraft:jukebox`, `minecraft:dispenser`, `minecraft:dropper`, `minecraft:brewing_stand`, `minecraft:enchanting_table`, `minecraft:end_portal`, `minecraft:daylight_detector`, `minecraft:hopper`, `minecraft:comparator`, `minecraft:shulker_box`, `minecraft:smoker`, `minecraft:blast_furnace`, `minecraft:lectern`, `minecraft:bell`, `minecraft:beehive`, `minecraft:sculk_sensor`, `minecraft:calibrated_sculk_sensor`, `minecraft:sculk_catalyst`, `minecraft:sculk_shrieker`, `minecraft:chiseled_bookshelf` and `minecraft:crafter`. Give each container a stack, a `CustomName` and a `lock`. Give a second container of each type of CTL-HLD-001 a `LootTable` and a `LootTableSeed`. Expected: the entry data of each type is the end tag, and no type gets a `block_entity_data`. | BES-KEY-001, BES-NET-005 |
| E9 | Run `tools/vanilla-server/experiments/block-entity-invalid/slots.py` with the path of an output file. It places a campfire, a shelf and a chest for each list of `Slot` tags with `setblock`. Then it stops the server, writes the same lists into the region file and starts the server again. A row of the output holds the slots and the counts of the client data and of the next save. Result: `slots.jsonl` in the same directory. The two sources give the same result. The next save of the game is equal to the client data. A chest holds the same stacks as the other two blocks, in the slots 0 to 26. The entry data of the chest is the end tag. | BES-KEY-007, STK-SAV-010 |
| E10 | Run `tools/vanilla-server/experiments/block-entity-invalid/entries.py`, which `persistence.md` states in its experiment E9. Result: `entries.jsonl` in the same directory. The client data and the next save of the vanilla server have the same `blockState`. A block with only an entry of an unknown `id` has no chunk entry. | BES-KEY-006, BES-NET-003 |

## 5. Intentional deviations

### Chunk entry of a kept entry

- **Rule:** BES-NET-003.
- **Reference:** the vanilla server writes no chunk entry for a block whose saved entry gives no
  block entity. Example: a skull whose entry has an unknown `id`. The run of experiment E10 shows
  it.
- **Reason:** the client then has one state for a block with a block entity type. The next chunk
  packet of the vanilla server can have the chunk entry, because a read of the block data makes a
  new block entity.
- **Visible to the client:** yes, only for an entry that a tool, a data pack or another version
  wrote.
- **Bug reference:** none.
- **Test:** a differential test does not use such an entry.

### Keys that the client does not use

- **Rule:** BES-KEY-001.
- **Reference:** the vanilla server sends `LootTable` and `LootTableSeed` in the client data of a
  `minecraft:decorated_pot` that has a loot table. It sends `lock` in the client data of a
  `minecraft:beacon` that has a lock.
- **Reason:** the vanilla client makes no use of these keys. The seed lets a modified client
  predict the loot of the pot. The lock tells a modified client which item opens the beacon.
- **Visible to the client:** no. The vanilla client shows the same pot and the same beacon. The
  run of experiment E2 shows these keys in the chunk entries and in `block_entity_data` of the
  vanilla server.
- **Bug reference:** none.
- **Test:** a differential test removes these three keys from the vanilla client data before it
  compares the client data.

### Unknown keys and invalid values stay in the save

- **Rule:** BES-KEY-006 and BES-KEY-007.
- **Reference:** the vanilla server does not keep an unknown key. The next save of the column has no
  unknown key, at the first level and inside a value. Only a free compound keeps its keys. The next
  save also has no invalid value, and no stack of `Items` that BES-KEY-007 makes absent.
- **Reason:** SAVE-CHUNK-001 keeps the saved form of a block entity. A server owner or a plugin can
  hold data at an unknown key, and the server must not lose it. An invalid value can come from a
  data pack that the owner removed, for example a banner pattern.
- **Visible to the client:** no. The client data has no unknown key and no invalid value.
- **Bug reference:** none.
- **Test:** a differential test of the saves removes the unknown keys and the invalid values before
  it compares a block entity.

### A dialog that does not decode

- **Rule:** BES-KEY-006 and BES-KEY-005.
- **Reference:** the vanilla server drops only an optional field of the dialog that is not valid.
  Example: `pause:"x"` is absent from the client data, and the click event stays. For an unknown
  `type`, it drops the click event, and the text stays. The next save has the same value as the
  client data. The run of experiment E6 shows both cases.
- **Reason:** one result for each dialog that does not decode needs no list of the optional fields
  of each dialog type. The save keeps the dialog for its owner.
- **Visible to the client:** yes, only for a dialog that a command, a data pack or a tool wrote with
  an invalid optional field. A click on the text then opens no dialog.
- **Bug reference:** none.
- **Test:** a differential test does not use a dialog with an invalid field.

## 6. Unresolved

None.
