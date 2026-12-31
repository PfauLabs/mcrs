# Item stack: behavioural specification

Version: see `assets/minecraft/version.json`.

This document states the item stack as data: its parts, its component patch, its count, and each
format that carries it. It states the meaning of four component types, and it lists each component
type of this game version.

Sections 8.1 to 8.9 state the shape of 49 component types. For
each other component type that section 7 does not state, this document gives only the row of
section 8. The shape file of STK-SHP-065 states the shape of each component type as data. It also
states the shape of eight values that are not components (standalone roots).

## 0. Conventions

### 0.1 Terms

- **Server**, **client**, **vanilla server**, **clientbound**, **serverbound**, **VarInt**: as
  `login.md`, section 0.1, defines them.
- **Identifier**, **registry**, **tag**: as `registry.md`, section 0.1, defines them.
- **Item**: an entry of the registry `minecraft:item`.
- **Air**: the item `minecraft:air`.
- **Component type**: an entry of the registry `minecraft:data_component_type`.
- **Type id**: the numeric id of a component type in that registry.
- **Item id**: the numeric id of an item in the registry `minecraft:item`.
- **Component**: one value of one component type.
- **Prototype**: the set of components that an item has. A prototype has at most one component for
  each component type. Each stack of the item has the same prototype.
- **Count**: the number of items that a stack holds. The count of the empty stack is 0. STK-CNT-001
  states the range of the count of each other stack.
- **Count field**: the integer that a format carries for the count. Its range can be larger than
  the range of the count (STK-CNT-003).
- **Component patch**: a set of patch entries, with at most one patch entry for each component type.
- **Patch entry**: a value entry or a removal entry.
- **Value entry**: a component type and a component of that type.
- **Removal entry**: a component type alone.
- **Stack**: an item, a count and a component patch.
- **Effective component**: the component that a read of a stack gives for a component type
  (STK-PAT-002).
- **Empty stack**: the stack that holds nothing (STK-EMP-001).
- **Normal form**: a component patch that has no patch entry without effect (STK-PAT-004).
- **Saved form**: the form of a value as a tree of maps, lists, strings and numbers. NBT, SNBT and
  JSON carry a saved form.
- **Wire form**: the form of a value as bytes in a packet.
- **Bounds**: the first byte of a wire stack in a packet and the first byte after it
  (STK-NET-002).
- **Network NBT**: one NBT tag in a packet. It has the type byte and the payload, and no name.
- **Saved type**: a component type that has a saved form (STK-TYP-002).
- **Item template**: an item, a count and a component patch that is data of another value
  (section 6.6). An item template is not empty.
- **Hashed stack**: the short form of a stack that the client sends in the `container_click`
  packet (section 6.7).
- **Maximum stack size**, **maximum damage**, **damage value**: the numbers that STK-CMP-001,
  STK-CMP-002 and STK-DMG-002 define.
- **Strict validation**: the checks of STK-VAL-001.
- **Player name**: a string of 0 to 16 UTF-16 code units, each in the range `U+0021..U+007E`
  (STK-SHP-024).
- **Property**: a name, a value and an optional signature, all strings, in a profile
  (STK-SHP-025).
- **Property group**: the properties of one profile with one name (STK-SHP-025).
- **Full profile**, **partial profile**: the two forms of the component `minecraft:profile`
  (STK-SHP-023).
- **Dynamic profile**: a partial profile with no property and with exactly one of a player name and
  a UUID (STK-SHP-027).
- **Sound event**: a reference to an entry of the registry `minecraft:sound_event`, or an inline
  sound event (STK-SHP-029).
- **Entry set**: a tag of one registry, or a list of entries of that registry (STK-SHP-077).
- **Entity type set**: a tag or a list of entries of the registry `minecraft:entity_type`
  (STK-SHP-030).
- **Colour**: an int with an alpha, a red, a green and a blue channel (STK-SHP-032).
- **Referenced value**: a reference to an entry of a registry, or an inline value of that registry
  (STK-SHP-033).
- **Effect instance**: a status effect with its amplifier, its duration and its flags
  (STK-SHP-034).
- **Dye colour**: one of the 16 names of STK-SHP-048.
- **Entity data**: an entity type and a compound of free NBT (STK-SHP-049).
- **NBT depth**: the number of levels of the saved form of a stack in NBT (STK-TPL-009).
- **Item cost**: an item, a count and a list of components. It is one price of an offer of a
  merchant (section 6.8).
- **Listed component**: a component in the list of an item cost.
- **Payment slot**: one of the two slots of the trade screen that take the prices of an offer.
- **Standalone root**: a named entry of the section `roots` of the shape file. It gives the shape
  of a value that is not a component and not the value of a predicate type (STK-SHP-065).

### 0.2 Provenance

- `black_box_confirmed`: shown by an artefact that the game writes.
- `source_suggested_black_box_confirmed`: taken from the reference behaviour, and consistent with an
  artefact.
- `source_suggested`: taken from the reference behaviour, with no result. The confidence is at most
  medium.
- `design`: a choice of this project. The rule states the reason.
- `unresolved`: not decided. Section 10 collects these items.

### 0.3 Artefacts cited

- `assets/mcrs/reports/registries.json`: the registry report of the game. It gives each type id
  and each item id.
- `assets/mcrs/reports/packets.json`: the packet id report of the game.
- `assets/mcrs/item_definition/`: one file for each item, which the game writes through
  `tools/vanilla-oracle`. STK-PRO-002 states the keys.
- `assets/mcrs/registry_definition/mob_effect.json` and
  `assets/mcrs/registry_definition/potion.json`: the colour of each effect kind and the effects of
  each potion. The task `dumpDefinitions` of `tools/vanilla-oracle` writes them. STK-SHP-063 states
  the keys.
- The fixtures `hash_ops`, `item_plain`, `item_nested`, `item_records`, `item_holders`,
  `item_registry_refs` and `inventory_packets` of `tools/fixtures.json`. The codecs of the game write each expected value of these goldens.
- `docs/spec/fixtures/item-component-shapes.json`: the shape file. STK-SHP-065 states it.
- `docs/spec/fixtures/item-component-samples.json`: the samples that the game wrote for the cases
  of `tools/item-component-samples/cases.json` (experiment E32), `defaults.json` (experiment E37),
  `read-samples.json` (experiment E38) and `limits.json` (experiment E39) of the same directory.
- `docs/spec/fixtures/item-component-wire-reads.json`: the values that the game read from the wire
  forms of `tools/item-component-samples/wire-reads.json` (experiment E33).
- `tools/item-component-samples/follow-ups.json`: the cases of experiment E35.
- `tools/item-component-samples/registry-ids.json`: the entries of experiment E36.
- `tools/item-component-samples/defaults.json`: the cases of experiment E37.
- `tools/item-component-samples/read-samples.json`: the cases of experiment E38.
- `tools/item-component-samples/limits.json`: the cases of experiment E39.
- `tools/item-component-samples/quota.json`: the cases of experiment E40.
- `tools/item-component-samples/unknown-names.json`: the cases of experiment E42.
- `tools/item-component-samples/settled-reads.json` and `out-of-range-writes.json`: the cases of
  experiment E44.
- `tools/item-component-samples/repeated-keys-and-zero.json`: the cases of experiment E45.
- `tools/item-component-samples/book_and_numbers.py`: the script that writes the cases of
  experiment E46.
- `docs/spec/fixtures/item-component-absent-fields.json`: the meaning of each absent field in each
  release (experiment E47). `tools/vanilla-oracle/absent-fields/measure.py` writes it.
- `tools/vanilla-server/experiments/predicate-roots/make_pack.py`: the script that writes the data
  pack of experiment E43.
- `tools/vanilla-server/experiments/block-entity-invalid/slots.jsonl`: the slots of saved stacks in
  three block entities (experiment E9 of `block-entity-sync.md`).
- `docs/spec/fixtures/item-unknown-names.json`: the output of the game for the cases of experiment
  E42.
- `docs/spec/fixtures/item-saved-numbers.json`: numbers of an item template in NBT, in range and out
  of range, with the result of the game (experiment E48).
- `assets/mcrs/reports/names.json`: the entry names of each registry, in a list for each registry.

### 0.4 ID prefixes

| Prefix | Subject |
|--------|---------|
| `STK-PRO` | prototypes |
| `STK-PAT` | the component patch |
| `STK-EMP` | the empty stack |
| `STK-CNT` | the count |
| `STK-EQ` | equality and the stack rule |
| `STK-SAV` | the saved stack |
| `STK-CMD` | the command form |
| `STK-NET` | the wire stack |
| `STK-TPL` | the item template |
| `STK-HSH` | the hashed stack and the hash |
| `STK-CST` | the item cost |
| `STK-CMP` | the four component types of section 7 |
| `STK-DMG` | damage of a stack |
| `STK-VAL` | strict validation |
| `STK-TYP` | the list of component types |
| `STK-SHP` | the shapes of the component types of sections 8.1 to 8.11, the standalone roots, and the colour of a potion contents value (STK-SHP-063) |

### 0.5 Notation

A byte string is in hexadecimal. `u32le(x)` is the 4 bytes of a 32-bit value, least significant
byte first. An integer range `a..b` includes `a` and `b`.

## 1. Items and prototypes

**STK-PRO-001** (`black_box_confirmed`, semantic). Each item has one prototype. The game fixes the
prototype. A data pack cannot change a prototype in this game version.

**STK-PRO-002** (`black_box_confirmed`, semantic). The file
`assets/mcrs/item_definition/<path>.json` gives the prototype of the item `minecraft:<path>`. The
root object has the key `format_version` and the object `minecraft:item`. The value of
`format_version` is the string `1.21.130` in each file. The object `minecraft:item` has these keys:

| Key | Value |
|-----|-------|
| `description.identifier` | the identifier of the item |
| `description.protocol_id` | the item id |
| `components` | the prototype: a map from the identifier of a component type to the saved form of the component, as JSON |
| `block_placer` | optional: the identifier of the block that the item places |
| `crafting_remainder` | optional: the item template that stays in the crafting grid after a craft, in the saved form of STK-TPL-002 |

In the item definitions, 1166 of 1686 files have `block_placer`. Five files have
`crafting_remainder`: `honey_bottle` and `dragon_breath` give `minecraft:glass_bottle`, and
`water_bucket`, `lava_bucket` and `milk_bucket` give `minecraft:bucket`. Each of the five uses the
map form with only the key `id`. A reader of `crafting_remainder` accepts each form of
STK-TPL-002, the string form too.

**STK-PRO-003** (`source_suggested_black_box_confirmed`, semantic). A component of a prototype can
refer to an entry or a tag of a registry by its identifier. An implementation must read the
prototypes after it loads the registries and the tags. The file of `minecraft:diamond_sword`
shows a tag: the component `minecraft:repairable` has `#minecraft:diamond_tool_materials`.

**STK-PRO-004** (`black_box_confirmed`, semantic). Each prototype in the item definitions has a
component for each of these component types: `minecraft:max_stack_size`, `minecraft:lore`,
`minecraft:enchantments`, `minecraft:repair_cost`, `minecraft:use_effects`,
`minecraft:attribute_modifiers`, `minecraft:rarity`, `minecraft:break_sound`,
`minecraft:tooltip_display`, `minecraft:attack_animation`, `minecraft:interact_animation`,
`minecraft:item_name`, `minecraft:item_model` and `minecraft:dispense_behavior`. An implementation
must not assume this for an item that a later game version adds. It must read the file.

**STK-PRO-005** (`black_box_confirmed`, semantic). No prototype has a component of a component
type that is not a saved type. Thus the JSON of STK-PRO-002 can state each prototype in full.

**STK-PRO-006** (`source_suggested_black_box_confirmed`, semantic). A prototype that has
`minecraft:damage` has a maximum stack size of 1. In the item definitions, 84 items have
`minecraft:max_damage`. Each of them has `minecraft:damage` with the value 0 and
`minecraft:max_stack_size` with the value 1.

**STK-PRO-007** (`source_suggested`, semantic). Air has a prototype as each other item has. A stack
of air is the empty stack (STK-EMP-001), so no read of a stack gives a component of air.

## 2. The component patch

**STK-PAT-001** (`source_suggested_black_box_confirmed`, semantic). A component patch has at most
one patch entry for each component type. A value entry states that the stack has that component.
A removal entry states that the stack does not have a component of that component type.

**STK-PAT-002** (`source_suggested`, semantic). A read of a stack for a component type gives one
of three results:

| Result | Condition | Effective component |
|--------|-----------|---------------------|
| overridden | the patch has a value entry for the component type | the component of the value entry |
| removed | the patch has a removal entry for the component type | none |
| default | the patch has no patch entry for the component type | the component of the prototype, or none when the prototype has none |


**STK-PAT-003** (`source_suggested`, semantic). A read of the empty stack gives no effective
component for each component type.

**STK-PAT-004** (`source_suggested`, semantic). A patch entry has no effect in these two cases:

- a value entry whose component is equal to the component of the prototype for that component type;
- a removal entry for a component type that the prototype does not have.

A component patch is in normal form when it has no such patch entry.

**STK-PAT-005** (`source_suggested`, semantic). The component patch of each stack is in normal
form. A reader of a stack in each format of section 6 must drop each patch entry without effect.
A writer of a stack thus writes no such patch entry. This rule does not apply to the patch of an
item template (STK-TPL-007). It does not apply to the reader of a hashed stack: a hashed stack
carries a hash in place of each value, and the reader keeps each entry for STK-HSH-003.

**STK-PAT-006** (`source_suggested`, semantic). A change of one component of a stack keeps the
normal form:

| Change | Prototype | Result in the patch |
|--------|-----------|---------------------|
| set a component | has an equal component | no patch entry for the component type |
| set a component | has a different component, or none | a value entry |
| remove a component | has a component | a removal entry |
| remove a component | has none | no patch entry for the component type |


**STK-PAT-007** (`design`, semantic). Two components of one component type are equal when their
saved forms are equal as trees. In a tree, the order of the keys of a map has no effect. The
order of the elements of a list has an effect. For a component type that is not a saved type, two
components are equal when their wire forms are equal.

Reason: a client can observe equality only
through a format.

The saved form of this rule is the form that the writer gives for the component. It is not the
input text of a reader. Two inputs that decode to one component are thus equal. STK-EQ-005 states
equality of two numbers in floating point. STK-EQ-006 states equality of two numbers in free NBT.
STK-SHP-017 states one exception for `minecraft:tooltip_display`. STK-SHP-027 states the exceptions
for `minecraft:profile`.

**STK-PAT-008** (`source_suggested`, semantic). A component patch can have a value entry for a
component type that the prototype does not have. A component patch can have a value entry for
each component type, also for a type that has no use for that item.

## 3. The empty stack

**STK-EMP-001** (`source_suggested_black_box_confirmed`, semantic). A stack is the empty stack when
one of these conditions is true:

- the item is air;
- the count is 0 or less.

Only one empty stack exists. A reader of a format that has an empty stack must give the empty stack
for such a value. The saved stack has no empty stack: its reader gives an error (STK-SAV-002,
STK-CNT-003).

**STK-EMP-002** (`source_suggested`, semantic). The empty stack has the item air, the count 0 and
an empty component patch. No data of the item, the count or the patch of the value that became
empty remains.

**STK-EMP-003** (`source_suggested_black_box_confirmed`, wire). Each format writes the empty stack
as this table states.

| Format | Form of the empty stack |
|--------|-------------------------|
| saved stack (STK-SAV-001) | none. The owner of the field omits the field. |
| optional saved stack (STK-SAV-008) | the empty map `{}` |
| saved stack with slot (STK-SAV-010) | none. The list has no element for that slot. |
| command form (STK-CMD-001) | none |
| wire stack (STK-NET-001) | the byte `00` |
| wire stack that is not empty (STK-NET-006) | none. A writer and a reader report an error. |
| wire stack with length prefix (STK-NET-007) | the byte `00` |
| item template (STK-TPL-001) | none |
| optional item template (STK-TPL-005) | the byte `00` |
| hashed stack (STK-HSH-001) | the byte `00` |


## 4. The count

**STK-CNT-001** (`design`, deviation). The count of a stack that is not empty is in the range
`1..99`. The count of the empty stack is 0. An item template has a count in the same range. Each
reader of a stack or of an item template in section 6 gives a value with such a count, the empty
stack or an error (STK-CNT-003, STK-CNT-009), except the reader of the hashed stack (section 6.7),
which keeps each count field for the comparison. No operation gives a stack with another count
(STK-CNT-008).

Reason: a count larger than 99 has no saved form (STK-CNT-004). The game cannot save such a stack,
and the client cannot send it back in a `set_creative_mode_slot` packet. Deviations D3 and D12
state where the reference holds a count out of this range.

**STK-CNT-002** (`source_suggested`, semantic). The maximum stack size of a stack is an effective
component (STK-CMP-001). A patch can change it for one stack. A stack can have a count larger than
its maximum stack size. Each reader of section 6 accepts such a count when the count is in
`1..99`. No reader compares the count with the maximum stack size. STK-CNT-007 states the places
where the game rejects such a stack or limits its count.

**STK-CNT-003** (`source_suggested_black_box_confirmed`, wire). Each reader gives this result for
the count field. A cell that names STK-CNT-009 has the result that STK-CNT-009 states.

| Format | Count field | 0 or less | `1..99` | Larger than 99 |
|--------|-------------|-----------|---------|----------------|
| saved stack, saved stack with slot, optional saved stack | int; an absent field is 1 | an error (STK-CNT-006) | the count | an error (STK-CNT-006) |
| item template, saved form | int; an absent field is 1 | an error (STK-TPL-002) | the count | an error (STK-TPL-002) |
| wire stack | VarInt | the empty stack | the count | STK-CNT-009 |
| wire stack that is not empty | VarInt | a decode error | the count | STK-CNT-009 |
| wire stack with length prefix | VarInt | the empty stack | the count | a decode error (STK-NET-009) |
| item template, wire form | VarInt | a decode error for 0; STK-CNT-009 for a negative count | the count | STK-CNT-009 |
| hashed stack | VarInt | no error | no error | no error |

The command form has no count field. STK-CMD-006 states the count that a command gives. A wire
stack can have a count field of 0 or less, also with a length prefix. The reader then reads no
other field of that stack (STK-NET-001). The optional saved stack gives the empty stack only for
the map `{}` (STK-SAV-008), never for a count. The reader of the hashed stack keeps each value of
the count field. A present hashed stack with a count field out of `1..99` thus matches no stack
that is not empty (STK-HSH-003).

**STK-CNT-004** (`source_suggested`, semantic). A stack with a count larger than 99 has no saved
form. The writer reports an error and writes no stack for it.

**STK-CNT-005** (`design`, semantic). A server must not send a wire stack with a count larger than
99. Reason: the client cannot send that stack back in a `set_creative_mode_slot` packet, and the
client cannot save it.

**STK-CNT-006** (`source_suggested_black_box_confirmed`, semantic). A count field in a saved stack is an error when it
is out of `1..99` or is not a number. The partial result is the stack with the count 1. The two
kinds of reader are those of STK-SAV-006:

- A reader of a world file reports the error and gives the stack with the count 1. In a list of
  saved stacks with slot, that element keeps its slot, and the reader reads the other elements. The
  `nbt` of `summon` and the block entity data of `setblock` have the same reader.
- Each other reader refuses the stack.

E17 of `persistence.md` confirms the reader of a chunk for the counts 0, 100, -1, 256 and `"x"`
(`docs/spec/fixtures/nbt-narrow-fields.json`, `chest_stack` and `lectern_book`). The statements about
`summon`, `setblock` and each other reader have the label `source_suggested`.

These two bullets state the reference. In mcrs, no reader gives the count 1 to such a stack: deviation
D23 states the result.

Experiment for `summon` and `setblock`: run `summon item` with `Item:{id:"stone",count:200}`. Run `setblock` with
`chest{Items:[{Slot:0b,id:"stone",count:200},{Slot:1b,id:"dirt",count:2}]}`. Read both with
`data get`. The stone has the count 1 in both, and the dirt has the count 2. The counts 0 and `"x"`
give the same result.

**STK-CNT-007** (`source_suggested`, semantic). These places reject a stack with a count larger than
its maximum stack size, or limit the count:

| Place | Result for a count larger than the maximum stack size |
|-------|-------------------------------------------------------|
| a stack from an item template (STK-TPL-006) | the empty stack |
| a stack from the command form (STK-CMD-006) | the command fails with `arguments.item.overstacked` |
| the command `give` | the command divides the count into stacks (`command-give.md`) |
| the `set_creative_mode_slot` packet | the server changes no slot (INV-CRE-003 of `inventory.md`) |
| the result of a loot table | the evaluation divides the stack (LOOT-OUT-001 of `loot.md`) |
| the command `item modify` | the count of the result becomes the maximum stack size of the result |
| a merge of two stacks | the count of the result is not larger than the maximum stack size (STK-EQ-004) |

A reader of section 6 is not such a place (STK-CNT-002). The document of each other place states
its own result.

**STK-CNT-008** (`design`, semantic). An operation that decreases the count to 0 or less gives the
empty stack (STK-EMP-002). An operation must not increase the count above 99. The document of each
operation that increases a count states its limit. That limit is the maximum stack size, the
capacity of a slot (ITX-LIM-002 of `inventory-transactions.md`) or another number in `1..99`.
Reason: STK-CNT-001. U6 states an operation of the reference that gives a larger count.

**STK-CNT-009** (`design`, deviation). These readers are stricter than the reference:

| Format | Count field | Result |
|--------|-------------|--------|
| wire stack | larger than 99 | a decode error |
| wire stack that is not empty | larger than 99 | a decode error |
| item template, wire form | negative, or larger than 99 | a decode error |

The reference readers of the wire stack and of the wire stack that is not empty give a stack for
each count field larger than 99 (D3). The reference reader of the wire form of an item template
gives an item template for each count field that is not 0 (D12). A writer must not write a count
out of `1..99`.

The decode error of this table occurs when the reader gives the stack, not when the reader finds
the bounds of the stack (STK-NET-002). A count field larger than 99 does not change the bounds.

Reason: a count larger than 99 has no saved form (STK-CNT-004).

## 5. Equality and the stack rule

**STK-EQ-001** (`source_suggested`, semantic). Two stacks have the same item and components when
one of these conditions is true:

- the two stacks are empty;
- the two stacks are not empty, they have the same item, and their component patches are equal.

Two component patches are equal when they have patch entries for the same component types, of the
same kind, with equal components (STK-PAT-007). The count has no part in this relation.

**STK-EQ-002** (`source_suggested`, semantic). Two stacks are equal when they have the same item
and components and the same count.

**STK-EQ-003** (`source_suggested`, semantic). A stack can stack when these two conditions are
true:

- its maximum stack size is larger than 1;
- it cannot take damage (STK-DMG-001), or its damage value is 0.


**STK-EQ-004** (`source_suggested`, semantic). Two stacks can merge when they have the same item
and components. The count of the result must not be larger than the maximum stack size. The game
has no one merge rule for each caller. Some callers also do the check of STK-EQ-003, and other
callers do not:

| Caller | Check of STK-EQ-003 |
|--------|---------------------|
| the pick up click, the drag and the pick up all click of a menu | none |
| the quick move click of a menu, for a slot that is not empty | on the stack that moves |
| the insert of a stack into the inventory of a player | on the stack that receives |

The two stacks have the same components. The check thus gives the same answer for the stack that
moves and for the stack that receives. A caller without the check gives a different result only
for a stack that strict validation rejects (STK-VAL-001). Such a stack has a maximum stack size
larger than 1 and a damage value larger than 0. `inventory-transactions.md` states how a merge
moves the count.

**STK-EQ-005** (`source_suggested`, semantic). In equality of two components, two float values are
equal when one of these conditions is true:

- each of the two values is a NaN;
- no value is a NaN, and the two values have the same bit pattern.

The same rule applies to two double values. Equality does not use the numeric comparison of
IEEE 754. Thus each NaN is equal to each other NaN, with each payload and each sign. Thus `0.0`
and `-0.0` are not equal. This rule applies to STK-PAT-004, STK-PAT-006, STK-EQ-001 and STK-EQ-004.

**STK-EQ-006** (`source_suggested_black_box_confirmed`, semantic). In free NBT (STK-TYP-004), two numbers of different
tag kinds are not equal. For example, `{a:1}` and `{a:1b}` are not equal. Two float tags or two
double tags are equal as NBT-EQ-001 (`nbt.md`) states. A field with a known number kind is different: its
reader gives one number kind, and equality compares the values after the decode.

A tag never holds `-0.0` (NBT-NUM-001). Each source of a tag gives `+0.0`: the bytes of a save or of a
packet, SNBT, JSON and a command. Thus the two zeros differ only in a value that is not a tag:

| Left | Right | Equal |
|------|-------|-------|
| `custom_data` from the bytes of `-0.0` | `custom_data={v:0.0d}` or `custom_data={v:-0.0d}` of a command | yes |
| `custom_data={v:-0.0d}` of a command | `custom_data={v:0.0d}` of a command | yes |
| `custom_model_data={floats:[-0.0f]}` of a command | the same component with `0.0f` | yes: the reader gets the tag `0.0f` |
| a float field of a component from JSON or from the wire form, with `-0.0` | the same component with `0.0` | no (STK-EQ-005) |

The last row has the label `source_suggested`. A save in NBT makes its two values equal (STK-SHP-083).
Experiment E49 confirms the other rows.

## 6. Formats

### 6.1 The saved stack

**STK-SAV-001** (`source_suggested_black_box_confirmed`, wire). The saved stack is a map with
these keys:

| Key | Saved form | Reader | Writer |
|-----|------------|--------|--------|
| `id` | a string: the identifier of the item | necessary | always writes it |
| `count` | an int | optional; the default is 1; the range is `1..99` | always writes it |
| `components` | a map: the component patch (STK-SAV-003) | optional; the default is an empty patch | omits it when the patch is empty |

In NBT, `count` is an Int tag. The order of the keys has no meaning. The reader ignores each other
key, for example `extra`. This sentence has the provenance `source_suggested`.

**STK-SAV-002** (`source_suggested`, semantic). The reader gives an error and no stack in each of
these cases:

- `id` is absent, or is not an identifier;
- `id` does not name an item;
- `id` names air.

STK-CNT-006 states the result of a wrong `count`.

The saved stack has no form for the empty stack.

**STK-SAV-003** (`source_suggested_black_box_confirmed`, wire). The component patch is a map. Each
key is one of these:

| Key | Value | Meaning |
|-----|-------|---------|
| `<type>` | the saved form of the component | a value entry |
| `!<type>` | the empty map `{}` | a removal entry |

`<type>` is the identifier of the component type. The writer writes it with the namespace.

**STK-SAV-004** (`source_suggested`, semantic). The reader accepts a key without a namespace and
gives it the namespace `minecraft`. The value of a `!<type>` key must be a map. The reader ignores
the keys of that map. A value that is not a map, for example `1b` or `"x"`, is an error of that
key (STK-SAV-005).

**STK-SAV-005** (`source_suggested`, semantic). A key of the patch is an error when one of these
conditions is true:

- `<type>` does not name a component type;
- `<type>` names a component type that is not a saved type;
- the value is not a valid saved form of the component;
- the value of a `!<type>` key is not a map (STK-SAV-004);
- an earlier key of the same kind names the same component type.

Two keys name the same component type when their identifiers are equal after the reader adds the
namespace. For example, `damage` and `minecraft:damage` are two value keys for one component type.
The second key in the order of the input is the error. A partial result keeps the entry of the
first key (STK-SAV-006).

A value key and a removal key for one component type are not an error for the reader. The patch
entry of the key that is later in the order of the input replaces the earlier one. JSON has the
order of the document. An NBT compound has no order, thus the result in NBT is not specified. A
writer must not write a value key and a removal key for one component type.


**STK-SAV-006** (`source_suggested_black_box_confirmed`, semantic). When a key of the patch is an error, the reader
reports the error. The reader then does one of these:

- A reader of a world file, such as a chunk, an entity file or the data of a player, gives the
  stack with the patch entries that decode. It logs each error.
- Each other reader, such as a command argument, a field of a data pack or a packet, refuses the
  stack.

In `minecraft:enchantments` and `minecraft:stored_enchantments`, a reader of a world file drops only
the entry with the unknown enchantment. It keeps the other entries of the component. A stack whose
`id` names no item has no partial result.

In `minecraft:sign_text_front` and `minecraft:sign_text_back`, a reader of a world file repairs the
value by the table of BES-KEY-005 (`block-entity-sync.md`). For example, a value with an unknown
`color` keeps its lines and gets the colour `black`. When that table gives the default side text, the
reader drops the entry of the component. The stack then has the value of the prototype. Experiment
E5 of `block-entity-sync.md` shows this paragraph for a sign stack in a chest.

The experiment read a chest and an entity from a save. It used no player file and no
`minecraft:stored_enchantments`. These two have the provenance `source_suggested`. Deviation D23
states what the server does with a world file.

**STK-SAV-007** (`source_suggested`, semantic). The reader of the saved stack does not do strict
validation. The reader accepts a count larger than the maximum stack size, and a damage value
equal to the maximum damage.

**STK-SAV-008** (`source_suggested`, wire). The optional saved stack is the saved stack or the
empty map `{}`. The writer writes `{}` for the empty stack. The reader gives the empty stack for a
map that has no keys.

**STK-SAV-009** (`source_suggested_black_box_confirmed`, semantic). The writer omits each patch
entry of a component type that is not a saved type. The writer reports no error for it. Thus the
saved form of a stack with such an entry has no key for that entry. A stack from the wire has a
saved form (STK-NET-009), also when its patch holds such an entry.

A write of one component of such a type to the saved form, outside a component patch, is an error.
The writer gives the error to its caller and gives no saved form. This paragraph has the provenance
`design`, because no observer of the game sees such a write.

Experiment E38 shows the omission. The wire form of `minecraft:use_remainder` with a value entry of
`minecraft:creative_slot_lock` gives a saved form without that entry. The fixture
`docs/spec/fixtures/item-component-samples.json` holds this sample.

**STK-SAV-010** (`source_suggested_black_box_confirmed`, wire). The saved stack with slot is the
saved stack with one more key:

| Key | Saved form | Reader | Writer |
|-----|------------|--------|--------|
| `Slot` | a byte, read as unsigned: `0..255` | optional; the default is 0 | always writes it, as a Byte tag |

The reader accepts each numeric tag. `Slot` is a place for an unsigned byte (REG-FLD-012):

- a Byte tag gives its 8 bits as an unsigned number. Thus `-1b` gives 255;
- each other numeric tag gives its integer part, toward zero. Thus `1s`, `1`, `1L`, `1.0f` and
  `1.75d` give 1, and `-0.5d` gives 0;
- a result out of `0..255` is an error, and the reader gives no stack (deviation D24).

A tag that is not a number is an error of the key. In `Items` of a block entity, such a key counts as
an absent key, so the slot is 0. For a player file, deviation D23 applies.

A list of such maps holds the slots of a container. The order of its elements has no meaning, with
one exception: when two elements have one slot, the slot holds the stack of the later element. An
element whose slot the container does not have gives no stack. The other elements stay. The writer
writes no element for a slot that holds the empty stack.

A slot number larger than 255 is an error of the writer. This sentence has the provenance
`source_suggested`. The statement about a player file has the provenance `design`. Experiment E9 of `block-entity-sync.md` shows the other statements for a
campfire, a shelf and a chest.

**STK-SAV-011** (`source_suggested_black_box_confirmed`, wire). The saved form has no other
variant for SNBT. In SNBT, the saved stack is the same map in the syntax of `snbt.md`. In JSON,
`count` is a number.

### 6.2 The command form

This section is the complete specification of the command argument type `minecraft:item_stack`.
The item predicate form of the argument type `minecraft:item_predicate` is not in this section.

**STK-CMD-001** (`source_suggested_black_box_confirmed`, client agreement). The command form
states an item and a component patch. It has no count and no form for the empty stack. Its
grammar is:

```
form     = item [ "[" [ entry { "," entry } [ "," ] ] "]" ]
entry    = type "=" value | "!" type
```

`item` is the identifier of an item. `type` is the identifier of a component type. `value` is the
SNBT of the saved form of the component, as `snbt.md` states it. Whitespace can occur before and
after each `entry`, `=` and `,`.

The argument type `minecraft:item_stack` reads one command form from the cursor:

1. Read `item` as an identifier (`argument-resource.md`, ARG-RES-001).
2. When the next character is `[`, read the patch. Else the form ends after `item`.
3. The cursor stays after the form. The command parser then expects a separator or the end
   (`command-parser.md`, CMD-PARSE-003).

The node of the argument in the commands packet has no properties and no suggestion type
(`command-give.md`, CMD-GIVE-001). The client makes the suggestions from its own registries. The
server sends no suggestion data for this argument.

**STK-CMD-002** (`source_suggested_black_box_confirmed`, client agreement). An identifier without a namespace gets the
namespace `minecraft`. A `type "=" value` entry is a value entry. A `"!" type` entry is a removal
entry.

The reader of `value` starts after the whitespace that follows `=`. It reads one tag, as
`snbt.md`, SNBT-ARG-001, states it. The cursor stays after the tag. The tag is then decoded with
the saved form of the component type and the registries of the server. A component type of the
form is a component type that has a saved form. A type without a saved form, for example
`minecraft:creative_slot_lock` or `minecraft:map_post_processing`, is an unknown type.

**STK-CMD-003** (`source_suggested_black_box_confirmed`, client agreement). The brackets and the
`,` obey these rules:

- `[]` is valid. It is the empty patch, so `stone[]` is equal to `stone`.
- One `,` after the last entry is valid before `]`. Thus `stone[damage=1,]` and
  `stone[damage=1 , ]` are equal to `stone[damage=1]`.
- A `,` at the end of the input is an error: `arguments.item.component.expected`, at the end.
- Whitespace before an entry is valid, also directly after `[`. Thus
  `stone[ damage = 1 , !food ]` is valid.
- `[` with optional whitespace and then `]` or `,` is an error. Only `[]`, with no character
  between the brackets, is the empty patch. After `[` and the whitespace, the parser reads an
  empty component type at the `]` or the `,`. Thus `stone[ ]` and `stone[,]` fail with
  `arguments.item.component.unknown` with `minecraft:`, at that `]` or `,`.
- Two entries without a `,` between them are an error: `parsing.expected` with `]`.

The `give` command and the `item replace … with` command read the form with the same rules.
`command-give.md`, CMD-GIVE-014, has the table of the texts, the errors and the positions.

**STK-CMD-004** (`source_suggested_black_box_confirmed`, client agreement). The parser gives these errors. Each error
is a translation key of the game. The parse stops at the first error, from left to right.

| Condition | Translation key | Arguments | Position |
|-----------|-----------------|-----------|----------|
| the identifier does not name an item | `argument.item.id.invalid` | the identifier | before the identifier |
| the input ends after `[` and whitespace, after `!`, or after `,` and optional whitespace | `arguments.item.component.expected` | none | the end |
| `type` does not name a component type of the form | `arguments.item.component.unknown` | the identifier | before the identifier |
| `type` names a component type of an earlier entry, of each kind | `arguments.item.component.repeated` | the identifier of the type | none |
| the tag of `value` does not decode | `arguments.item.component.malformed` | the identifier of the type, and a message | before `value` |
| a `=` or a `]` is missing, also when the input ends directly after `[` | `parsing.expected` | the missing character | as `command-give.md`, CMD-GIVE-014, shows |
| the text of `value` is not a valid tag | the error of `snbt.md` | as `snbt.md` states | as `snbt.md` states |

An error with a position is a parse error with a context (`commands-packet.md`, CMDP-EXEC-003).
The error `arguments.item.component.repeated` has no context, so it gives one red message. The
text of the message of `arguments.item.component.malformed` is of the kind unspecified.

The parser does the check for a repeated type directly after it reads `type`. It does the check
before it reads `=`, and before it reads `value`. Thus a repeated type gives
`arguments.item.component.repeated` also when the rest of its entry is invalid or absent. An
error in an earlier entry comes first, because the parse stops at that error. `command-give.md`,
CMD-GIVE-014, shows the cases.

**STK-CMD-005** (`source_suggested_black_box_confirmed`, semantic). The component patch of the
result is in normal form (STK-PAT-005). Thus a patch entry that the prototype already gives is
dropped:

| Text | Patch of the result |
|------|---------------------|
| `stone[!food]` | empty: stone has no `minecraft:food` |
| `stone[max_stack_size=64]` | empty: 64 is the value of the prototype |
| `apple[!food]` | the removal entry `minecraft:food` |
| `apple[max_stack_size=16]` | the value entry `minecraft:max_stack_size` 16 |

Provenance: `give_checks.json`, step `normal-form`. The item text of each result (CMD-GIVE-013)
shows the same patch in its hover.

**STK-CMD-006** (`source_suggested_black_box_confirmed`, semantic). A command that makes a stack
of count `n` from the command form does these checks, in this order:

1. If `n` is larger than the maximum stack size of the result, the error is
   `arguments.item.overstacked`. Its arguments are the identifier of the item and the maximum
   stack size.
2. If strict validation (STK-VAL-001) rejects the result, the error is
   `arguments.item.malformed`. Its argument is a message of the kind unspecified.

These errors come when the command runs, not when the parser reads the line. They have no context
(`commands-packet.md`, CMDP-EXEC-004). The command gives `n`:

- `item replace … with` gives its argument `count` (`command-item.md`, CMD-ITEM-014);
- `give` gives 1 (`command-give.md`, CMD-GIVE-004).

Examples, from a player:

| Command | Result |
|---------|--------|
| `item replace entity @s hotbar.8 with diamond_sword[max_stack_size=16] 17` | `arguments.item.overstacked` with `minecraft:diamond_sword` and 16 |
| `item replace entity @s hotbar.8 with diamond_sword[max_stack_size=16] 1` | `arguments.item.malformed` |
| `give @s diamond_sword[max_stack_size=16] 17` | `arguments.item.malformed` |

Provenance: `give_checks.json`, steps `order-item-overstacked`, `order-item-malformed` and
`order-give`.

**STK-CMD-007** (`source_suggested_black_box_confirmed`, semantic). The item `minecraft:air` is a
valid `item` of the command form. The parser reads its patch with the rules of STK-CMD-001 to
STK-CMD-004, so an unknown or malformed component is an error. The result is the empty stack
(STK-EMP-001), with each patch entry dropped. The checks of STK-CMD-006 then apply to the empty
stack:

| Text, count | Result |
|-------------|--------|
| `minecraft:air`, 1 | the empty stack |
| `minecraft:air[custom_name="x"]`, 1 | the empty stack; the slot that gets it becomes empty |
| `minecraft:air`, 2 | `arguments.item.overstacked` with `minecraft:air` and 1 |
| `minecraft:air[max_stack_size=5]`, 2 | `arguments.item.overstacked` with `minecraft:air` and 1 |
| `minecraft:air[max_damage=10,max_stack_size=5]`, 1 | the empty stack; strict validation does not reject it |
| `minecraft:air[damage=-1]`, 1 | `arguments.item.component.malformed` |
| `minecraft:air[foo=1]`, 1 | `arguments.item.component.unknown` with `minecraft:foo` |

`command-give.md`, CMD-GIVE-007, states what `give` does with the empty stack.

Provenance of STK-CMD-001 to STK-CMD-004 and STK-CMD-007: the probe scenario
`give_item_form.json`. Its steps cover each row of CMD-GIVE-014 for `give`. The steps
`item-comma-before-close` and `item-comma-at-end` give the same results for `item replace`. The
step `empty-patch` accepts `stone[]`. The step `air-form` runs the rows of the table of
STK-CMD-007 from the console. The steps `repeated-before-value`, `repeated-value-removal`,
`repeated-no-equals`, `repeated-at-end` and `malformed-before-repeated` give the rows of
CMD-GIVE-014 for a repeated type. The absence of suggestion data is `source_suggested`.


### 6.3 The wire stack

**STK-NET-001** (`source_suggested_black_box_confirmed`, wire). The wire stack has these fields,
in this order:

| Field | Form | Condition |
|-------|------|-----------|
| count | VarInt | always |
| item id | VarInt | count is larger than 0 |
| number of value entries, `A` | VarInt | count is larger than 0 |
| number of removal entries, `R` | VarInt | count is larger than 0 |
| value entries | `A` times: type id (VarInt), then the wire form of the component | count is larger than 0 |
| removal entries | `R` times: type id (VarInt) | count is larger than 0 |

The item id has no offset. The empty stack is the one byte `00`.

**STK-NET-002** (`source_suggested_black_box_confirmed`, wire). The wire form of a component
depends on its component type (STK-TYP-003). No length and no end mark separates two components.
A reader must know the wire form of each component type to read a stack.

Note: the bounds of a wire stack depend only on the sign of the count field, on the type ids of
STK-TYP-001 and on the wire form of each type. They do not depend on the item id or on an entry of a registry that a data pack
defines. A reader can thus find the bounds of a wire stack first and give the stack later. A reader
can also apply the context-free value checks of each component type while it finds the bounds.

**STK-NET-003** (`source_suggested`, wire). The reader gives a decode error for an item id or a
type id that names no entry. The reader gives the empty stack when the count is larger than 0 and
the item is air.

A type id that names no entry gives the decode error when the reader finds the bounds of the
stack (STK-NET-002). An item id that names no entry gives the decode error when the reader gives
the stack.

**STK-NET-004** (`design`, wire). A writer must not write two patch entries for one component
type. The order of the patch entries is the choice of the writer. What a reader does with two
patch entries for one component type is not specified. Reason: the vanilla client and the vanilla
server write each component type one time.

**STK-NET-005** (`source_suggested_black_box_confirmed`, wire). These packets carry a wire stack:
the clientbound `container_set_slot`, `container_set_content`, `set_cursor_item`,
`set_player_inventory` and `set_equipment`. A value of the item stack kind in the entity data
carries one too. In `container_set_content`, a VarInt number of wire stacks comes before the
stack of the cursor.

**STK-NET-006** (`source_suggested`, wire). The wire stack that is not empty has the same bytes
as the wire stack. A count of 0 or less is a decode error. A count larger than 0 with the item
air is also a decode error. In that case the reader reads the bytes of the patch before it gives
the error. A writer must not give it the empty stack. The result of a merchant offer uses this
format.

### 6.4 The wire stack with length prefix

**STK-NET-007** (`source_suggested_black_box_confirmed`, wire). The wire stack with length prefix
has the fields of STK-NET-001, with one change. In each value entry, a VarInt comes between the
type id and the component. This VarInt is the number of bytes of the wire form of the component.
The serverbound `set_creative_mode_slot` packet carries this format.

**STK-NET-008** (`source_suggested`, wire). A component type whose wire form has no bytes has the
length 0.

**STK-NET-009** (`source_suggested`, semantic). After the reader decodes a stack that is not
empty, the stack must have a saved form. The reader gives a decode error of the packet when one of
these conditions is true:

- the count is larger than 99;
- a component of a saved type in the patch has no valid saved form.

The check ignores the patch entries of a component type that is not a saved type. The check does
not do strict validation.

**STK-NET-010** (`source_suggested`, wire). The length of STK-NET-007 sets the bounds of the
component. The reader does this:

| Case | Result |
|------|--------|
| the length is negative | a decode error |
| the length is larger than the number of bytes that remain in the packet | a decode error |
| the wire form of the component needs more bytes than the length | a decode error |
| the wire form of the component uses fewer bytes than the length | a decode error |

After the component, the reader continues at the first byte after the length. The table applies
to the value entry of each component type, also of a type whose value the reader does not keep.
The length has no maximum of its own. A writer must write the exact length. The last case of the
table is stricter than the reference. Deviation D4 records the reference behaviour.

### 6.5 Where a nested format applies

**STK-NET-011** (`source_suggested`, wire). The length prefix of STK-NET-007 applies only to the
value entries of the outer stack. An item template inside a component uses the wire form of
STK-TPL-003, with no length prefix.

### 6.6 The item template

**STK-TPL-001** (`source_suggested_black_box_confirmed`, semantic). An item template has an item,
a count and a component patch. The item is not air and the count is in `1..99` (STK-CNT-001). A
component that holds stacks holds item templates (STK-TYP-004). An item template is data. It does
not change while its owner holds it.

**STK-TPL-002** (`source_suggested_black_box_confirmed`, wire). The saved form of an item template
is a map with these keys:

| Key | Saved form | Reader | Writer |
|-----|------------|--------|--------|
| `id` | a string: the identifier of the item | necessary | always writes it |
| `count` | an int, range `1..99` | optional; the default is 1 | omits it when the count is 1 |
| `components` | a map: the component patch (STK-SAV-003) | optional; the default is an empty patch | omits it when the patch is empty |

The reader also accepts one string, the identifier of the item. That string means the count 1 and
an empty patch. The writer always writes the map. The reader ignores each other key of the map.
Thus `{"id":"minecraft:stone","extra":1}` gives `{"id":"minecraft:stone"}` (experiment E46).

The item air is an error in the map and in the string form. The text of the error contains `Item
must not be minecraft:air`. A count out of `1..99` is an error with the text `Value must be within
range [1;99]: <count>`.

**STK-TPL-003** (`source_suggested_black_box_confirmed`, wire). The wire form of an item template
has these fields, in this order: item id (VarInt), count (VarInt), then the patch as STK-NET-001
states it. The item id comes before the count. This order is different from the order of the wire
stack.

**STK-TPL-004** (`source_suggested`, wire). A count of 0 or an item id of air in the wire form is a
decode error (STK-TPL-008). A negative count and a count larger than 99 are also decode errors
(STK-CNT-009). The reader accepts a count in `1..99` that is larger than the maximum stack size of
the item template. Strict validation then applies when a stack is made from it (STK-TPL-006).

**STK-TPL-005** (`source_suggested`, wire). The optional item template is one boolean byte, then
the item template when the byte is `01`.

**STK-TPL-006** (`source_suggested`, semantic). To make a stack from an item template, copy the
item, the count and the patch, then do strict validation. When strict validation rejects the
stack, the result is the empty stack.

**STK-TPL-007** (`source_suggested`, semantic). The game does not bring the patch of an item
template to normal form. The item template keeps each patch entry that its reader gets, also a
patch entry without effect (STK-PAT-004). The writers of the item template write each of these
patch entries. The hash of the component that owns the item template includes them
(STK-HSH-004). A stack that someone makes from the item template has a patch in normal form
(STK-TPL-006 and STK-PAT-005).

**STK-TPL-008** (`source_suggested_black_box_confirmed`, wire). The reader of the wire form of an
item template reads the item id, the count and the patch. Then it checks the item and the count. An
item of air or a count of 0 is a decode error with the text `Item must be non-empty`. The two causes
give the same text. When the patch has an error, the reader gives the error of the patch. Only the
reader of the saved form gives the text `Item must not be minecraft:air` (STK-TPL-002). These
component types use this reader in their wire forms:

| Component type | Item templates in the wire form |
|---|---|
| `minecraft:use_remainder` | one item template |
| `minecraft:sulfur_cube_content` | one item template |
| `minecraft:charged_projectiles` | each element of the list (STK-SHP-052) |
| `minecraft:bundle_contents` | each element of the list (STK-SHP-051) |
| `minecraft:container` | each element of the list, as an optional item template (STK-SHP-053) |
| `minecraft:pot_decorations` | each of the four sides, as an optional item template (STK-TPL-005) |

An optional item template with the byte `00` holds nothing, and the reader does no check. For
example, the wire form `01 00 01 00 00` of `minecraft:bundle_contents` has one element with the item
air and the count 1. It is a decode error with the text `Item must be non-empty`.

**STK-TPL-009** (`source_suggested`, wire). The NBT depth of a stack is the depth of the saved form
of the stack in NBT. That saved form is the tree that the writer of the saved stack writes
(STK-SAV-001), not the tree of the input. Count the depth in this way:

1. The Compound tag of the saved stack has the level 1.
2. A tag inside a Compound tag or a List tag has the level of that tag plus 1.
3. The NBT depth is the highest level of a Compound tag or a List tag in the tree.

Only a Compound tag and a List tag count. A tag of each other kind adds no level, also an array
tag. An empty Compound tag and an empty List tag count. A List tag counts also when its elements add
no level (STK-TPL-011). A wrapper of `nbt.md`,
NBT-LIST-004, is a Compound tag, thus it counts. The NBT reader counts in the same way. It refuses a
Compound tag or a List tag at a level above 512 (NBT-DEP-001).

The writer writes the map form of each value, also when the input has a short form. Thus the string
form of an item template (STK-TPL-002) counts as a map with the key `id`. Each kind of nesting adds
these levels from one item template to the item template inside it:

| Component type | Tags from an item template to the next item template | Levels |
|---|---|---|
| `minecraft:use_remainder`, `minecraft:sulfur_cube_content` | the map `components`, the next item template | 2 |
| `minecraft:pot_decorations` | the map `components`, the map of the component, the next item template | 3 |
| `minecraft:bundle_contents`, `minecraft:charged_projectiles` | the map `components`, the list, the next item template | 3 |
| `minecraft:container` | the map `components`, the list, the map of the slot, the next item template | 4 |

A component of each other type adds the levels of its own saved form. For example,
`minecraft:custom_data` of the outer stack is a Compound tag at the level 3. Thus its own tree can
have at most 510 levels in a stack with an NBT depth of 512.

A file or a packet can hold the saved stack below its own root. The NBT reader of that file counts
the levels from the root of the file. Thus the file can be deeper than 512 levels when the stack is
not. See U5.

**STK-TPL-010** (`design`, deviation). Each reader of a stack must refuse a stack with an NBT depth
larger than 512. A stack with the NBT depth 512 is valid. The readers give these results:

| Reader | Result of a refusal |
|---|---|
| the wire stack (STK-NET-001 and STK-NET-006) | a decode error |
| the wire stack with length prefix (STK-NET-007) | a decode error |
| the item cost (STK-CST-001 and STK-CST-009) | a decode error |
| the saved stack (STK-SAV-001, STK-SAV-008 and STK-SAV-010), in each format | an error and no stack |

The rule applies to each kind of nesting, also to a component type that a later game version adds.
The same limit applies to an item template that a reader reads alone, for example in a data pack
file. The map of that item template has the level 1, as the map of a saved stack. The reader must
stop at the first level above 512. It must not overflow its own stack, also for a chain that fills
a whole packet. The text of the error is not specified.

Reason: a reader must not overflow its stack. Each stack must also have a saved form that the NBT
reader can read again. Deviation D11 records the reference behaviour.

A bundle chain of `n` levels is a stack of `minecraft:bundle` with one item template in
`minecraft:bundle_contents`. The item templates of the levels 1 to `n − 1` are bundles of the same
form, each with the item template of the next level. The item template of the level `n` is
`{"id":"minecraft:stone"}`. A container chain of `n` levels has the same form, with
`minecraft:shulker_box` and one map with the slot 0 in `minecraft:container`. In a bundle chain, the
item template of the level `k` has the NBT level `1 + 3k`. In a container chain, it has the NBT
level `1 + 4k`. These stacks show the boundary:

| Stack | NBT depth | Result |
|---|---|---|
| a bundle chain of 170 levels | 511 | valid |
| a bundle chain of 170 levels, the level 170 with the patch `{"minecraft:max_stack_size":64}` | 512 | valid |
| a bundle chain of 170 levels, the level 170 with the patch `{"minecraft:lore":[]}` | 513 | refused |
| a bundle chain of 171 levels | 514 | refused |
| a container chain of 127 levels | 509 | valid |
| a container chain of 127 levels, the level 127 with the patch `{"minecraft:custom_data":{"a":{}}}` | 512 | valid |
| a container chain of 128 levels | 513 | refused |

**STK-TPL-011** (`source_suggested_black_box_confirmed`, wire). A List tag has one level in the
count of STK-TPL-009, whatever the kind of its elements. This applies to a List of Byte, Short, Int,
Long, Float or Double tags, to a List with no elements and to a List of Compound tags. An array tag
has no level. Each NBT reader refuses a Compound tag or a List tag at a level above 512. These
readers count in the same way:

| Reader | Root tag |
|---|---|
| the reader of a network NBT | one tag with no name |
| the reader of a saved NBT file | one Compound tag with an empty name |

A reader must give the same result when it keeps a tag and when it skips a tag. For example, a read
that keeps only some fields of a compound skips the other fields. It refuses a List of Byte tags at
the level 513 in a skipped field.

In the table, a chain of `n` Compound tags has the root at the level 1. Each Compound tag holds the
next one with the key `a`. The last Compound tag holds the inner tag with the key `a`. Each List
tag that is not empty has one element. The fixture `docs/spec/fixtures/nbt-depth.json` holds each
case (experiment E41).

| Compound tags in the chain | Inner tag | Deepest level | Result |
|---|---|---|---|
| 512 | none | 512 | accepted |
| 513 | none | 513 | refused |
| 511 | a List of Byte, Short, Int, Long, Float or Double | 512 | accepted |
| 512 | a List of Byte, Short, Int, Long, Float or Double | 513 | refused |
| 511 | an empty List with the element kind End | 512 | accepted |
| 512 | an empty List with the element kind End | 513 | refused |
| 511 | an empty List with the element kind Compound | 512 | accepted |
| 512 | an empty List with the element kind Compound | 513 | refused |
| 510 | a List of one empty Compound tag | 512 | accepted |
| 511 | a List of one empty Compound tag | 513 | refused |
| 512 | a Byte array of one element | 512 | accepted |

### 6.7 The hashed stack

**STK-HSH-001** (`source_suggested_black_box_confirmed`, wire). The hashed stack has these fields,
in this order:

| Field | Form | Condition |
|-------|------|-----------|
| present | boolean byte | always |
| item id | VarInt | present is `01` |
| count | VarInt | present is `01` |
| number of value entries, `A` | VarInt, at most 256 | present is `01` |
| value entries | `A` times: type id (VarInt), then the hash of the component (int, big-endian) | present is `01` |
| number of removal entries, `R` | VarInt, at most 256 | present is `01` |
| removal entries | `R` times: type id (VarInt) | present is `01` |

The empty stack is the one byte `00`. A number of entries larger than 256 is a decode error. The
serverbound `container_click` packet carries a hashed stack for each changed slot and for the
cursor.

**STK-HSH-002** (`source_suggested`, wire). The value entries have no two entries with one type
id. The removal entries have no two entries with one type id. The order of the entries has no
meaning. The reader gives no decode error for a type id that occurs two times. For two value
entries with one type id, the reader keeps the hash of the last one. A type id that occurs two
times in the removal entries counts as one removal entry. A type id that names no component type
is a decode error. An item id of air is not a decode error.

**STK-HSH-003** (`source_suggested`, client agreement). A hashed stack matches a stack when one
of these conditions is true:

- the hashed stack is not present and the stack is empty;
- the hashed stack is present, the stack is not empty, and each condition of the list below is
  true.

The conditions are:

1. The item ids are equal.
2. The counts are equal.
3. The removal entries of the hashed stack name the same component types as the removal entries
   of the patch.
4. The hashed stack and the patch have the same number of value entries.
5. For each value entry of the patch, the hashed stack has a value entry of that type id. Its
   hash is equal to the hash of the component (STK-HSH-004).

A hashed stack that is present can also match the empty stack. The empty stack has the item air,
the count 0 and no patch entries (STK-EMP-002). Thus a present hashed stack with the item id of
air, the count 0 and no entries matches the empty stack in the reference. A writer must write the
empty stack as a hashed stack that is not present (STK-EMP-003).

`inventory-transactions.md` states what the server does when the stacks do not match.

**STK-HSH-004** (`source_suggested_black_box_confirmed`, client agreement). The hash of a
component is the hash of its saved form (STK-HSH-005). A reference to a registry entry in the
saved form is the identifier string, as the saved form of a world file has it. The writer of the
saved form must omit each optional field that the game omits, because an extra field changes the
hash.

The hash takes the saved form of the component itself. Two equal components can have different
saved forms, and thus different hashes. STK-SHP-027 gives an example. Deviation D7 states the
difference from the reference.

**STK-HSH-005** (`source_suggested_black_box_confirmed`, client agreement). The hash of a node of
the saved form is the CRC-32C checksum of a byte string. CRC-32C has the reflected polynomial
`0x82F63B78`, the start value `0xFFFFFFFF` and a final inversion of each bit. The byte string of
each node kind is:

| Node | Byte string |
|------|-------------|
| absent value | `01` |
| map | `02`, then the entries, then `03` |
| list | `04`, then `u32le(hash)` of each element in order, then `05` |
| byte | `06`, then 1 byte |
| short | `07`, then 2 bytes, least significant byte first |
| int | `08`, then 4 bytes, least significant byte first |
| long | `09`, then 8 bytes, least significant byte first |
| float | `0A`, then the 4 bytes of the IEEE 754 bits, least significant byte first |
| double | `0B`, then the 8 bytes of the IEEE 754 bits, least significant byte first |
| string | `0C`, then the number of UTF-16 code units as 4 bytes, then each code unit as 2 bytes, all least significant byte first |
| boolean | `0D 00` for false, `0D 01` for true |
| byte array | `0E`, then each byte, then `0F` |
| int array | `10`, then each int as 4 bytes, least significant byte first, then `11` |
| long array | `12`, then each long as 8 bytes, least significant byte first, then `13` |

The length field of the string node is the number of UTF-16 code units of the string. It is not
the number of bytes and it is not the number of code points. The field is an unsigned 32-bit
number of 4 bytes, least significant byte first. A code point above `U+FFFF` is 2 code units: the
high surrogate, then the low surrogate. Thus the string `a\u{1F600}b` has the length 4 and the
code units `0061 D83D DE00 0062`. Its byte string is
`0C 04000000 6100 3DD8 00DE 6200`.

The hash sets no limit on the length of a string, and it does not normalize the string. The
saved form and the wire form have their own limits, which their rules state. The fixture has no
case with a surrogate that has no pair.
 The table at the end of this section gives the input of each case of the
fixture `hash_ops`.

**STK-HSH-006** (`source_suggested_black_box_confirmed`, client agreement). An entry of a map is
`u32le(hash of the key)` then `u32le(hash of the value)`. The key is a string node. Sort the
entries by the hash of the key as an unsigned 32-bit number. For equal key
hashes, sort by the hash of the value in the same way. The smallest number comes first.

**STK-HSH-007** (`source_suggested_black_box_confirmed`, client agreement). The node kind of a
number is the kind that the saved form of the component type states. A small value does not
change the kind. For example, `minecraft:max_stack_size` is an int node, and a boolean field is a
boolean node.

**STK-HSH-008** (`source_suggested`, client agreement). A component whose type is not a saved
type has no hash. For example, `minecraft:map_post_processing` and
`minecraft:creative_slot_lock` have no hash.

1. **Server.** Condition 5 of STK-HSH-003 can need the hash of such a component. This occurs when
   conditions 1 to 4 are true, and the patch has a value entry of such a type. That value entry
   has no hash, so no hash of the hashed stack is equal to it. Condition 5 is then false, and the
   stacks do not match. The reference closes the connection instead (D22).
2. **Client.** The vanilla client fails with an error when it must hash such a component, and it
   sends no packet. The vanilla game does not get into this state. The client hashes only a slot
   that the click changes, and the carried stack. A click that takes the result of a cartography
   table or of a crafting grid first removes `minecraft:map_post_processing` from the taken
   stack, on the client and on the server. A click that does not take the result does not change
   the result slot.
3. **Slots.** A stack with a value entry of such a type occurs only in these places:
   - `minecraft:map_post_processing`: the result slot of a cartography table, of a crafting grid
     and of a crafter;
   - `minecraft:creative_slot_lock`: a stack that the creative screen of the client shows. The
     server never puts it into a slot;
   - `minecraft:additional_trade_cost`: no slot. A trade removes it from its result before the
     offer exists, and adds its value to the price (`loot-functions.md`, LOOT-MOD-019).

Item 1 has the kind deviation (D22) and the provenance `design`.

**STK-HSH-009** (`source_suggested_black_box_confirmed`, client agreement). The float node and the
double node of STK-HSH-005 take the bit pattern of the value without a change. The hash does not
make a NaN canonical. Thus two NaN values with different bit patterns have different hashes, and
`0.0` and `-0.0` have different hashes. Two components that are equal by STK-EQ-005 can thus have
different hashes. This occurs only for a NaN.

The reader and the writer of the saved form in JSON keep the bit pattern of a float and of a
double. The reader and the writer of the wire form also keep it. The saved form in NBT does not
keep `-0.0` (STK-SHP-083). For example, `{"sound_id":"mcrs:custom","range":-0.0}` of
`minecraft:break_sound` has the hash `1944855011`, and the same value with `0.0` has the hash
`1877251637`. Experiment E45 confirms these statements.

#### The inputs of the fixture `hash_ops`

The fixture `hash_ops` records one hash for each of 26 case names. The table below gives the
input of each case and the hash that the game wrote. The hash is a signed 32-bit number. The
input is a tree of the nodes of STK-HSH-005, in this notation:

- `absent` is the absent value.
- `byte 1`, `short -2`, `int 1`, `long -5`, `float 1.5` and `double -2.25` are number nodes of the
  kind and the width that the word states. Each number is decimal.
- `true` and `false` are boolean nodes. A boolean node is not a byte node.
- `"hello"` is a string node. Each character is ASCII, or an escape `\u{X}` with the code point
  in hexadecimal.
- `[a, b]` is a list node with the elements in order.
- `{"k": a, "m": b}` is a map node. The entries are in the order in which the game adds them.
  STK-HSH-006 sorts them, thus this order does not change the hash.
- `byte array [..]`, `int array [..]` and `long array [..]` are array nodes with the elements in
  order. Each element is a signed decimal number of the width of the array.

| Case | Input | Hash |
|------|-------|------|
| `empty` | `absent` | -1609117614 |
| `empty_map` | `{}` | -982207288 |
| `empty_list` | `[]` | -1978007022 |
| `a_byte_1` | `{"a": byte 1}` | -1990988826 |
| `a_int_1` | `{"a": int 1}` | -108872706 |
| `a_short_neg2` | `{"a": short -2}` | 2053373670 |
| `str_empty` | `""` | 1615905556 |
| `str_hello` | `"hello"` | 773640809 |
| `str_astral` | `"a\u{1F600}b"` | 2126615229 |
| `list_ints` | `[int 1, int -2, int 300]` | 2000803920 |
| `nested` | `{"inner": {"x": "y", "n": long -5}, "flag": byte 1, "pos": int array [1, 2, 3]}` | -1698105082 |
| `int_array` | `int array [7, -8, 9]` | 709107336 |
| `long_array` | `long array [1099511627776, -1]` | -309389825 |
| `byte_array` | `byte array [1, 2, -3]` | 1491979440 |
| `float` | `float 1.5` | -1709970540 |
| `double` | `double -2.25` | -17727433 |
| `long` | `long 1234567890123` | -556570646 |
| `bool_true` | `true` | -1019818302 |
| `bool_false` | `false` | 828198337 |
| `byte_true` | `byte 1` | 1791337955 |
| `list_of_bools` | `[true, false]` | 1072798967 |
| `sixteen_keys` | a map with 16 entries, see below | 1387017585 |
| `mixed_sign_keys` | `{"k": "v", "k2": "v2", "count": "1", "id": "x"}` | 1656600283 |
| `key_a` | `"a"` | 754812039 |
| `key_h` | `"h"` | -1572085944 |
| `key_p` | `"p"` | 10153329 |

Notes on the cases:

- `sixteen_keys`: the keys are the 16 strings of one letter from `"a"` to `"p"`, in that order.
  The value of each key is an int node with the code point of the letter. Thus the entries are
  `"a": int 97`, `"b": int 98`, and so on to `"p": int 112`.
- `long_array`: the first element is 2 to the power 40.
- `byte_true`: the case is a byte node, not a boolean node. Compare its hash with `bool_true`.
- `a_byte_1`, `a_int_1`, `a_short_neg2`, `nested`: the value 1 of the key `"a"` and of the key
  `"flag"` is a byte node, not a boolean node.
- `mixed_sign_keys`: each value is a string node. The value of `"count"` is the string `"1"`.
  As a signed number, each of the 4 key hashes is negative. Thus this case does not separate the
  signed order from the unsigned order of STK-HSH-006.
- `key_a`, `key_h`, `key_p`: each case is one string node, not a map. They give three of the key
  hashes of `sixteen_keys`. As signed numbers, the hash of `"h"` is negative and the hashes of
  `"a"` and `"p"` are positive. Thus `sixteen_keys` fails when an implementation sorts the key
  hashes as signed numbers.

### 6.8 The item cost

**STK-CST-001** (`source_suggested_black_box_confirmed`, wire). The wire form of an item cost has
these fields, in this order:

| Field | Form |
|-------|------|
| item id | VarInt |
| count | VarInt |
| number of listed components, `N` | VarInt |
| listed components | `N` times: type id (VarInt), then the wire form of the component (STK-NET-002) |

The item id has no offset. No length comes between the type id and the component, as in the wire
stack (STK-NET-001) and unlike the wire stack with length prefix (STK-NET-007). The label
`merchant_offers` of the fixture `inventory_packets` has these item costs:

| Item cost | Wire form |
|-----------|-----------|
| 3 `minecraft:emerald`, no listed component | `8C08 03 00` |
| 1 `minecraft:diamond`, `minecraft:max_stack_size` 16 and `minecraft:custom_name` `"x"` | `8B08 01 02 01 10 06 08 0001 78` |

**STK-CST-002** (`source_suggested_black_box_confirmed`, wire). The optional item cost is one
Boolean, then the item cost when the Boolean is `01`. Each offer of the clientbound
`merchant_offers` packet starts with these fields, in this order:

1. the first price: an item cost;
2. the result: a wire stack that is not empty (STK-NET-006);
3. the second price: an optional item cost.

The other fields of the offer come after the second price. In the same fixture, the offer without a
second price has `00` there. The offer with a second price of 4 `minecraft:stone` has
`01 01 04 00` there.

**STK-CST-003** (`source_suggested`, wire). The list of an item cost has only value entries. No
form for a removal entry exists. Thus an item cost cannot require that a stack does not have a
component. The empty list is the one byte `00` and lists no component. The order of the listed
components has no meaning. A writer can write each order, and a reader must accept each order.

The part `components` of the wire form of a block predicate (STK-SHP-067) has the same form as
this list.

**STK-CST-004** (`source_suggested`, wire). The reader of an item cost gives a decode error of the
packet when one of these conditions is true:

- the item id names no item;
- the number of listed components is negative;
- a type id names no component type;
- the reader of the wire form of a listed component gives an error, as in a wire stack.

Each component type of STK-TYP-001 can be a listed component, also a type that is not a saved type
(STK-TYP-002). The reader does not do the check of STK-NET-009. It does not do strict validation
(STK-VAL-001). The number of listed components has no maximum of its own. STK-CST-006 limits it to
the number of component types.

**STK-CST-005** (`design`, deviation). The item of an item cost must not be air. The count must be
in `1..99`. A writer must not write an item cost that breaks this rule. The reader gives a decode
error of the packet for the item air, and for a count out of `1..99`. Reason: an item cost is a
price of at least one item, and its stack (STK-CST-008) must have a valid count (STK-CNT-001).
Deviation D19 records the reference behaviour.

**STK-CST-006** (`design`, deviation). An item cost has at most one listed component for each
component type. A writer must not write two listed components of one component type. The reader
gives a decode error of the packet when two listed components have one type id. This is true also
when the two components are equal. Reason: the list states one expected component for each
component type, and the saved form of the list is a map. Deviation D20 records the reference
behaviour.

**STK-CST-007** (`source_suggested`, client agreement). A stack matches an item cost when each of
these conditions is true:

- the stack is not empty;
- the stack has the item of the item cost;
- for each listed component, the stack has an effective component of that component type, and the
  two components are equal (STK-EQ-005 and STK-EQ-006).

The count of the stack and of the item cost has no part in the match. A component that the item
cost does not list has no part in the match. An item cost with the empty list matches each stack
of its item. The list has the meaning of the field `components` of an item predicate
(`predicates.md`, PRED-ITM-004).

The vanilla client uses the match in these two places, and the server must agree with it:

- When the player selects an offer, the client moves the stacks that match each price from the
  inventory to the payment slots. The server does the same move for the `select_trade` packet.
- The client and the server put a result into the result slot only when the stack in each payment
  slot matches its price. The specification of trades states the check of the count and the order
  of the payment slots.

**STK-CST-008** (`source_suggested`, semantic). The stack of an item cost has the item of the item
cost and a count. Its effective components are the components of the prototype, with each listed
component in place of the component of its type. The vanilla client shows each price of an offer as
the stack of its item cost. Thus the tooltip of a price shows the listed components. The
specification of trades states the count that the client shows.

**STK-CST-009** (`design`, deviation). The NBT depth of an item cost is the NBT depth of its stack
(STK-CST-008). The reader of an item cost must refuse an item cost with an NBT depth larger than
512, as STK-TPL-010 states for a stack. Deviation D11 records the reference behaviour.

## 7. Four component types

### 7.1 Forms and ranges

**STK-CMP-001** (`source_suggested_black_box_confirmed`, semantic). `minecraft:max_stack_size`
holds one integer. The maximum stack size of a stack is the effective component, or 1 when the
stack has no such effective component. Most prototypes have the value 64.

**STK-CMP-002** (`source_suggested_black_box_confirmed`, semantic). `minecraft:max_damage` holds
one integer. The maximum damage of a stack is the effective component, or 0 when the stack has no
such effective component.

**STK-CMP-003** (`source_suggested_black_box_confirmed`, semantic). `minecraft:damage` holds one
integer. `minecraft:unbreakable` holds no data. Only its presence has a meaning.

**STK-CMP-004** (`source_suggested_black_box_confirmed`, wire). The forms of the four component
types are:

| Component type | Type id | Saved form | Range of the saved form | Wire form |
|----------------|---------|------------|-------------------------|-----------|
| `minecraft:max_stack_size` | 1 | int | `1..99` | VarInt |
| `minecraft:max_damage` | 2 | int | 1 or more | VarInt |
| `minecraft:damage` | 3 | int | 0 or more | VarInt |
| `minecraft:unbreakable` | 4 | the empty map `{}` | none | no bytes |

A value out of the range is not a valid saved form (STK-SAV-005). The reader of the wire form does
not check the range.

**STK-CMP-005** (`design`, wire). A server must not send a component of STK-CMP-004 with a value
out of the range of its saved form. Reason: the client cannot save or hash that component.

### 7.2 Damage

**STK-DMG-001** (`source_suggested`, semantic). A stack can take damage when these three
conditions are true:

- it has an effective component `minecraft:max_damage`;
- it has an effective component `minecraft:damage`;
- it has no effective component `minecraft:unbreakable`.


**STK-DMG-002** (`source_suggested`, semantic). The damage value of a stack is the value of the
effective component `minecraft:damage`, or 0 when the stack has none. The result is limited to the
range from 0 to the maximum damage.

**STK-DMG-003** (`source_suggested`, semantic). A write of the damage value limits the new value
to the range from 0 to the maximum damage. Then it sets the component `minecraft:damage`
(STK-PAT-006).

**STK-DMG-004** (`source_suggested`, semantic). A stack is damaged when it can take damage and its
damage value is larger than 0. A stack is broken when it can take damage and its damage value is
equal to the maximum damage or larger.

**STK-DMG-005** (`source_suggested`, semantic). To apply an amount of damage `a` to a stack, do
these steps:

1. If the stack cannot take damage, stop. The stack does not change.
2. If `a` is 0, stop. The stack does not change.
3. Write the damage value plus `a` as the new damage value (STK-DMG-003).
4. If the stack is broken, the stack breaks (STK-DMG-006).

`a` can be negative. A negative amount decreases the damage value. The holder and the enchantments
of the stack can change `a` or cancel the damage before step 1. Another document states that.

**STK-DMG-006** (`source_suggested`, semantic). When a stack breaks, its count decreases by 1. The
operation reports that the stack broke, and reports the item. A stack with the count 1 thus
becomes the empty stack. When a stack with a count larger than 1 breaks, the remainder keeps its
damage value. That value is equal to the maximum damage or larger, so the remainder is broken
(STK-DMG-004). Thus each later damage amount above 0 breaks one more item (STK-DMG-005).

**STK-DMG-007** (`source_suggested`, semantic). A second operation applies damage and never
breaks the stack. It limits the new damage value to the range from 0 to the maximum damage minus
1. The count does not change.

**STK-DMG-008** (`source_suggested`, semantic). The next unit of damage breaks a stack when two
conditions are true. The stack can take damage. Its damage value is equal to the maximum damage
minus 1, or larger.

### 7.3 Strict validation

**STK-VAL-001** (`source_suggested`, semantic). Strict validation rejects a stack when one of
these conditions is true. A parity test compares the result, and not which condition gave it.

1. The stack has an effective component `minecraft:max_damage` and its maximum stack size is
   larger than 1.
2. An item template in an effective component `minecraft:container`, `minecraft:bundle_contents`
   or `minecraft:charged_projectiles` has a count larger than its own maximum stack size.
3. The count is larger than the maximum stack size.
4. The stack is broken (STK-DMG-004).
5. An effective component `minecraft:bundle_contents` has a weight out of range (`bundle.md`,
   BND-WGT-004). A weight larger than 1 is not a reason to reject.

Condition 5 is `source_suggested_black_box_confirmed` (`bundle.md`, experiment BND-E1:
`bundle-out-of-range-strict`).

**STK-VAL-002** (`source_suggested`, semantic). Strict validation applies in these places:

| Place | Result of a rejection |
|-------|-----------------------|
| a stack from an item template (STK-TPL-006) | the empty stack |
| a stack from the command form (STK-CMD-006) | the command fails |
| a loot function that sets the components of a stack | the stack keeps the patch that it had before |

Strict validation does not apply to the reader of a saved stack (STK-SAV-007) or of a wire stack.

**STK-VAL-003** (`source_suggested`, semantic). No rule connects `minecraft:damage` and
`minecraft:max_damage` in the patch at decode. A stack can have `minecraft:damage` without
`minecraft:max_damage`. Such a stack cannot take damage, and its damage value is 0.

## 8. The component types

**STK-TYP-001** (`black_box_confirmed`, wire). This game version has 123 component types, with the
type ids `0..122`. The registry `minecraft:data_component_type` in
`assets/mcrs/reports/registries.json` is the source of the type ids. An implementation must read
the type ids from that file.

**STK-TYP-002** (`source_suggested`, semantic). Three component types are not saved types:
`minecraft:creative_slot_lock`, `minecraft:additional_trade_cost` and
`minecraft:map_post_processing`. Each other component type is a saved type. The writer of the
saved stack omits a patch entry of these three types (STK-SAV-009).

**STK-TYP-003** (`source_suggested_black_box_confirmed`, wire). Each component type can occur in a
wire stack. The column "Wire" of the table states the kind of the wire form:

- `own`: the component type has a binary wire form of its own. This document states that form.
  A rule of sections 8.1 to 8.9 states it for 49 types in text. The shape file (STK-SHP-065)
  states it for each type as a tree of nodes, and STK-SHP-085 states the bytes of each kind of
  node. The samples of the shape file hold a wire form that the game wrote. The specification of
  a domain states the meaning of a component, never its wire form.
- `NBT`: the wire form is the saved form of the component as one network NBT.


**STK-TYP-004** (`source_suggested_black_box_confirmed`, semantic). The column "Stacks" has `yes`
when a component of the type holds item templates. `minecraft:custom_data`,
`minecraft:entity_data`, `minecraft:bucket_entity_data` and `minecraft:block_entity_data` hold
free NBT. That NBT can hold saved stacks, but the component does not read them.

Each identifier in the table has the namespace `minecraft`.

| Type id | Component type | Saved | Wire | Stacks | Purpose |
|---------|----------------|-------|------|--------|---------|
| 0 | `custom_data` | yes | NBT | no | Free NBT of a pack or a tool. The game gives it no meaning. |
| 1 | `max_stack_size` | yes | own | no | The maximum stack size (section 7). |
| 2 | `max_damage` | yes | own | no | The maximum damage (section 7). |
| 3 | `damage` | yes | own | no | The damage value (section 7). |
| 4 | `unbreakable` | yes | own | no | The stack cannot take damage (section 7). |
| 5 | `use_effects` | yes | own | no | Sprint, vibrations and speed of the holder while the holder uses the item. |
| 6 | `custom_name` | yes | own | no | The name that a player or a pack gave to the stack. |
| 7 | `minimum_attack_charge` | yes | own | no | The attack charge, from 0 to 1, that an attack with the item needs. |
| 8 | `damage_type` | yes | own | no | The damage type of an attack with the item. |
| 9 | `item_name` | yes | own | no | The default name of the item. |
| 10 | `item_model` | yes | own | no | The identifier of the item model. |
| 11 | `lore` | yes | own | no | The lines of text below the name in the tooltip. |
| 12 | `rarity` | yes | own | no | The rarity, which sets the colour of the name. |
| 13 | `enchantments` | yes | own | no | The enchantments of the stack and their levels. |
| 14 | `can_place_on` | yes | own | no | The blocks on which a player in adventure mode can place the item. |
| 15 | `can_break` | yes | own | no | The blocks that a player in adventure mode can break with the item. |
| 16 | `attribute_modifiers` | yes | own | no | The attribute modifiers that the item gives in a slot. |
| 17 | `custom_model_data` | yes | own | no | Numbers, flags, strings and colours for the item model. |
| 18 | `tooltip_display` | yes | own | no | Hides the tooltip, or the lines of some component types. |
| 19 | `repair_cost` | yes | own | no | The added cost of the next anvil operation. |
| 20 | `creative_slot_lock` | no | own | no | Marks a slot of the creative screen of the client. |
| 21 | `enchantment_glint_override` | yes | own | no | Forces the glint on or off. |
| 22 | `intangible_projectile` | yes | NBT | no | A projectile from this stack cannot be picked up. |
| 23 | `food` | yes | own | no | Nutrition and saturation of the item. |
| 24 | `consumable` | yes | own | no | How a holder consumes the item, and the effects. |
| 25 | `use_remainder` | yes | own | yes | The stack that replaces the item after use. |
| 26 | `use_cooldown` | yes | own | no | The cooldown after use, and its group. |
| 27 | `damage_resistant` | yes | own | no | The damage types that do not hurt the item. |
| 28 | `tool` | yes | own | no | Mining speeds and correct blocks of a tool. |
| 29 | `weapon` | yes | own | no | Damage to the item for each attack, and the time it disables a block. |
| 30 | `attack_range` | yes | own | no | The reach and the hitbox margin of an attack. |
| 31 | `enchantable` | yes | own | no | The enchantment value of the item. |
| 32 | `equippable` | yes | own | no | The slot, sound and model of the item as equipment (STK-SHP-028). |
| 33 | `repairable` | yes | own | no | The items that repair this item in an anvil. |
| 34 | `glider` | yes | own | no | The item lets its wearer glide. |
| 35 | `tooltip_style` | yes | own | no | The identifier of the tooltip style. |
| 36 | `death_protection` | yes | own | no | The item prevents the death of its holder, with effects. |
| 37 | `blocks_attacks` | yes | own | no | How the item blocks attacks while the holder uses it. |
| 38 | `piercing_weapon` | yes | own | no | The data of a piercing attack. |
| 39 | `kinetic_weapon` | yes | own | no | The data of a charge attack. |
| 40 | `attack_animation` | yes | own | no | The swing of an attack and its duration. |
| 41 | `interact_animation` | yes | own | no | The swing of an interaction and its duration. |
| 42 | `additional_trade_cost` | no | own | no | The added price of a trade result. |
| 43 | `block_transformer` | yes | own | no | The set of block changes that a use of the item on a block applies. |
| 44 | `villager_food` | yes | own | no | The food value of the item for a villager. |
| 45 | `dispense_behavior` | yes | NBT | no | The behaviour list of a dispenser that holds the item (STK-SHP-084, DSP-DAT-005 of `dispenser.md`). |
| 46 | `stored_enchantments` | yes | own | no | The enchantments that an enchanted book holds. |
| 47 | `dye` | yes | own | no | The dye colour that the item supplies. |
| 48 | `dyed_color` | yes | own | no | The colour of a dyed item. |
| 49 | `map_id` | yes | own | no | The number of the map. |
| 50 | `map_decorations` | yes | NBT | no | The added icons of a map. |
| 51 | `map_post_processing` | no | own | no | A lock or a scale operation that waits for a map. |
| 52 | `charged_projectiles` | yes | own | yes | The projectiles in a crossbow. |
| 53 | `bundle_contents` | yes | own | yes | The stacks in a bundle. |
| 54 | `potion_contents` | yes | own | no | The potion, its colour and its custom effects. |
| 55 | `potion_duration_scale` | yes | own | no | The factor on the duration of the potion effects. |
| 56 | `suspicious_stew_effects` | yes | own | no | The effects of a suspicious stew. |
| 57 | `writable_book_content` | yes | own | no | The pages of a book and quill. |
| 58 | `written_book_content` | yes | own | no | The title, author, generation and pages of a written book. |
| 59 | `trim` | yes | own | no | The material and pattern of an armour trim. |
| 60 | `debug_stick_state` | yes | NBT | no | The property that the debug stick selected for each block. |
| 61 | `entity_data` | yes | own | no | The type and NBT of the entity that the item makes. |
| 62 | `bucket_entity_data` | yes | NBT | no | The NBT of the entity in a bucket. |
| 63 | `block_entity_data` | yes | own | no | The type and NBT of the block entity that the item places. |
| 64 | `instrument` | yes | own | no | The instrument of a goat horn. |
| 65 | `provides_trim_material` | yes | own | no | The trim material that the item supplies. |
| 66 | `ominous_bottle_amplifier` | yes | own | no | The amplifier of an ominous bottle. |
| 67 | `jukebox_playable` | yes | own | no | The song that a jukebox plays for the item. |
| 68 | `provides_banner_patterns` | yes | own | no | The banner patterns that the item supplies in a loom. |
| 69 | `recipes` | yes | NBT | no | The recipes that a knowledge book gives. |
| 70 | `lodestone_tracker` | yes | own | no | The target of a lodestone compass. |
| 71 | `firework_explosion` | yes | own | no | The explosion of a firework star. |
| 72 | `fireworks` | yes | own | no | The flight duration and the explosions of a rocket. |
| 73 | `profile` | yes | own | no | The player profile of a head. |
| 74 | `note_block_sound` | yes | own | no | The sound of a note block below this head. |
| 75 | `banner_patterns` | yes | own | no | The layers of a banner or a shield. |
| 76 | `base_color` | yes | own | no | The base colour of a shield. |
| 77 | `pot_decorations` | yes | own | yes | The four sides of a decorated pot. |
| 78 | `container` | yes | own | yes | The stacks in the slots of a container item. |
| 79 | `block_state` | yes | own | no | The block state properties that the placed block gets. |
| 80 | `bees` | yes | own | no | The bees in a nest or a hive. |
| 81 | `sulfur_cube_content` | yes | own | yes | The stack that a sulfur cube holds. |
| 82 | `lock` | yes | NBT | no | The predicate of the key that opens the placed container. |
| 83 | `container_loot` | yes | NBT | no | The loot table and seed of a container that is not yet open. |
| 84 | `break_sound` | yes | own | no | The sound when the stack breaks. |
| 85 | `compostable` | yes | own | no | The chance that the item adds a layer in a composter. |
| 86 | `cooking_fuel` | yes | own | no | The burn time and speed of the item as fuel. |
| 87 | `brewing_fuel` | yes | own | no | The uses and speed of the item as fuel of a brewing stand. |
| 88 | `mob_visibility` | yes | own | no | Changes how well some mobs see the wearer. |
| 89 | `villager/variant` | yes | own | no | The variant of a villager. |
| 90 | `wolf/variant` | yes | own | no | The variant of a wolf. |
| 91 | `wolf/sound_variant` | yes | own | no | The sound variant of a wolf. |
| 92 | `wolf/collar` | yes | own | no | The collar colour of a wolf. |
| 93 | `fox/variant` | yes | own | no | The variant of a fox. |
| 94 | `salmon/size` | yes | own | no | The size of a salmon. |
| 95 | `parrot/variant` | yes | own | no | The variant of a parrot. |
| 96 | `tropical_fish/pattern` | yes | own | no | The pattern of a tropical fish. |
| 97 | `tropical_fish/base_color` | yes | own | no | The base colour of a tropical fish. |
| 98 | `tropical_fish/pattern_color` | yes | own | no | The pattern colour of a tropical fish. |
| 99 | `mooshroom/variant` | yes | own | no | The variant of a mooshroom. |
| 100 | `rabbit/variant` | yes | own | no | The variant of a rabbit. |
| 101 | `pig/variant` | yes | own | no | The variant of a pig. |
| 102 | `pig/sound_variant` | yes | own | no | The sound variant of a pig. |
| 103 | `cow/variant` | yes | own | no | The variant of a cow. |
| 104 | `cow/sound_variant` | yes | own | no | The sound variant of a cow. |
| 105 | `chicken/variant` | yes | own | no | The variant of a chicken. |
| 106 | `chicken/sound_variant` | yes | own | no | The sound variant of a chicken. |
| 107 | `zombie_nautilus/variant` | yes | own | no | The variant of a zombie nautilus. |
| 108 | `frog/variant` | yes | own | no | The variant of a frog. |
| 109 | `horse/variant` | yes | own | no | The variant of a horse. |
| 110 | `painting/variant` | yes | own | no | The variant of a painting. |
| 111 | `llama/variant` | yes | own | no | The variant of a llama. |
| 112 | `axolotl/variant` | yes | own | no | The variant of an axolotl. |
| 113 | `cat/variant` | yes | own | no | The variant of a cat. |
| 114 | `cat/sound_variant` | yes | own | no | The sound variant of a cat. |
| 115 | `cat/collar` | yes | own | no | The collar colour of a cat. |
| 116 | `sheep/color` | yes | own | no | The colour of a sheep. |
| 117 | `shulker/color` | yes | own | no | The colour of a shulker. |
| 118 | `provides_pottery_pattern` | yes | own | no | The pot pattern that the item supplies. |
| 119 | `sign_text_front` | yes | own | no | The front text of the sign that the item places. |
| 120 | `sign_text_back` | yes | own | no | The back text of the sign that the item places. |
| 121 | `waxed` | yes | own | no | The sign that the item places is waxed. |
| 122 | `cushion/color` | yes | own | no | The colour of a cushion. |

A component type from `villager/variant` to `cushion/color`, except `provides_pottery_pattern`,
holds data of an entity or a block entity. The item copies the data to the entity or the block
entity that it makes.

### 8.1 Shapes of the first batch

This section states the shape of 15 component types. The counts of prototypes come from the 1686
files of `assets/mcrs/item_definition/`.

**STK-SHP-001** (`source_suggested_black_box_confirmed`, wire). Each rule from STK-SHP-006 to
STK-SHP-020, and each rule of sections 8.2 to 8.9 that names a component type, states it in a table. The
columns are:

- "Field": the key of the field in the saved form. `(value)` means that the component is one
  value and not a map.
- "Saved form": the form of the value (STK-SHP-002).
- "Range": the values that the reader of the saved form accepts.
- "Absent": `necessary`, or the default that the reader takes when the key is absent.
- "Wire form": the bytes of the field. The wire form has the fields in the order of the rows.

These statements apply to each table:

- A value out of the range is not a valid saved form (STK-SAV-005). This is true also for an
  optional field.
- The reader of the saved form ignores a key that the table does not list.
- The writer of the saved form always writes a necessary field.
- The writer of the saved form omits an optional field whose value is equal to its default.
  STK-SHP-065 states the one exception to this statement. An extra key changes the hash
  (STK-HSH-004).
- The wire form has each field, also a field whose value is equal to its default. When the wire
  form of a field with a default starts with a Boolean, the writer writes `00` for a value equal to
  the default (STK-SHP-065).
- The reader of the wire form does not check the range, unless the rule states a check.
- A number of elements in the wire form is a VarInt. A negative number is a decode error.
- "No limit" means that only the size of the file or of the packet limits the length.

The item definitions show the omitted defaults: 29 prototypes have `minecraft:tool` with only the
key `rules`.

**STK-SHP-002** (`source_suggested_black_box_confirmed`, wire). The tables use these forms:

| Form | Saved form in NBT | Saved form in JSON | Hash node | Wire form |
|------|-------------------|--------------------|-----------|-----------|
| int | Int tag | number | int | VarInt |
| float | Float tag | number | float | 4 bytes, IEEE 754, big-endian |
| double | Double tag | number | double | 8 bytes, IEEE 754, big-endian |
| boolean | Byte tag, `0b` or `1b` | `false` or `true` | boolean | one byte, `00` or `01` |
| identifier | String tag | string | string | String (32767) of `login.md`, section 0.2 |
| text | STK-SHP-004 | STK-SHP-004 | as the saved form | one network NBT of the saved form |
| entry of a registry | String tag: the identifier of the entry | string | string | VarInt: the numeric id of the entry in that registry |
| name of a list | String tag | string | string | VarInt: the id of the name (STK-SHP-003) |

An int is a signed 32-bit integer. The reader of an identifier accepts a string without a
namespace and gives the namespace `minecraft`. The writer always writes the namespace. A string
that is not an identifier is an error in each format. An identifier or a numeric id that names no
entry of the registry is an error in each format.

The reader of the saved form in NBT accepts a number of each numeric tag kind for an int, a float
or a double. It converts the number to the kind of the field:

| Field | Input | Result |
|-------|-------|--------|
| int | Byte tag or Short tag | the same value |
| int | Long tag | the low 32 bits of the value |
| int | Float tag or Double tag | the value without its fraction, toward zero; a value out of the int range gives the nearest limit; a NaN gives 0 |
| float | an integer tag | the nearest float |
| float | Double tag | the nearest float; a value out of the float range gives an infinity |
| double | each numeric tag | the nearest double |

The reader checks the range after the conversion. Thus `minecraft:max_stack_size` as `64b`, `64L`
or `64.5f` gives 64. The `count` of a saved stack as a Byte tag or a Short tag is valid. A String
tag is an error.

The reader of a boolean in NBT accepts each numeric tag. The value is false when the number is
equal to zero, and true for each other number. Thus `2b` and `0.5f` are true. A NaN is true. A
String tag is an error.

In JSON, an int, a float or a double needs a JSON number, and a boolean needs `false` or `true`.
A JSON boolean for a number is an error. A JSON number for a boolean is an error.

The reader of an int in JSON uses the value of the number, not its spelling. It removes the
fraction, toward zero. It then keeps the low 32 bits of the integer. The reader checks the range
after the conversion. Experiment E46 confirms this paragraph.

Thus `3.5` gives 3, and `3000000000` and `3000000000.5` give -1294967296. `1e10` gives 1410065408,
and `-3e9` gives 1294967296. Deviation D13 applies to an integer out of the range -2^63 to
2^64 − 1. It also applies to a number with a fraction or an exponent and more than 15 significant
digits.

A data pack file is an exception: each int and each long in it follows REG-FLD-007. The two
paragraphs above apply to each other JSON.

The reader of the wire form takes the byte `00` as false and each other byte as true. This applies
to each Boolean of the wire form of section 8, also to a Boolean before an optional field. Thus
`02` and `FF` of `minecraft:enchantment_glint_override` give `true`. The writer writes only `00`
and `01`. Experiment E46 confirms this paragraph.

The writer always writes the tag kind of the first table. The statements on a different tag kind
have the provenance `source_suggested`.

**STK-SHP-003** (`source_suggested_black_box_confirmed`, wire). A name of a list is one of a fixed
set of strings. The reader of the saved form compares the string exactly. Each other string is an
error. The wire form is the id of the name. These lists occur in more than one rule:

| List | Names and ids |
|------|---------------|
| operation | `add_value` 0, `add_multiplied_base` 1, `add_multiplied_total` 2 |
| slot group | `any` 0, `mainhand` 1, `offhand` 2, `hand` 3, `feet` 4, `legs` 5, `chest` 6, `head` 7, `armor` 8, `body` 9, `saddle` 10 |
| display type | `default` 0, `hidden` 1, `override` 2 |

A writer must write an id of the list. The item definitions show the names `add_value`,
`add_multiplied_total`, `mainhand`, `body`, `head`, `feet`, `chest`, `legs` and `hidden`.

**STK-SHP-004** (`source_suggested_black_box_confirmed`, wire). A text is a text component of the
game. Its saved form is a string, a map or a list. `text-component.md` states
the text component, its canonical form, its equality and its hash. The rules of this section put no limit on the length of a
text, except the page bound of a page of `minecraft:written_book_content` (STK-SHP-072). The writer writes a plain text without style as one string. The wire form is one network
NBT. Its reader gives a decode error for an NBT that is deeper than 512 levels. It also gives a
decode error for an NBT with a charge larger than the quota of STK-SHP-076. Two texts are equal when their content, their style and their children are
equal (STK-PAT-007).

**STK-SHP-005** (`source_suggested_black_box_confirmed`, wire). A server must not send a
component of section 8 with a value out of the range of its saved form. Reason: the client cannot
save or hash that component.

No vanilla writer writes an id that is not in a list of names. The reader of the wire form must give
a decode error for such an id. A negative id and an id in a gap of a list with gaps, for example
the id 6 of `minecraft:rabbit/variant`, are such ids. This applies to each list of names of section 8. The provenance of
this paragraph is `design`. Deviation D16 records the reference behaviour, and experiment E33 shows
it. Each case of the fixture `docs/spec/fixtures/item-component-wire-reads.json` has the expected
outcome `decode_error`. A case with the field `json` is a case of this paragraph, and that field
is the value that the reference reader gives. A case without that field is a number above a
`max` (STK-SHP-073), and the reference reader also gives a decode error.

**STK-SHP-006** (`source_suggested_black_box_confirmed`, wire). `minecraft:max_stack_size`:

| Field | Saved form | Range | Absent | Wire form |
|-------|------------|-------|--------|-----------|
| `(value)` | int | `1..99` | necessary | VarInt |

Limits: none. Equality: the two values are equal. Prototypes: each prototype has this component.
The value is 64 for 1368 prototypes, 1 for 249 prototypes and 16 for 69 prototypes. See STK-CMP-001.

**STK-SHP-007** (`source_suggested_black_box_confirmed`, wire). `minecraft:max_damage`:

| Field | Saved form | Range | Absent | Wire form |
|-------|------------|-------|--------|-----------|
| `(value)` | int | `1..2147483647` | necessary | VarInt |

Limits: none. Equality: the two values are equal. Prototypes: 84 prototypes have this component,
with 40 different values. The other 1602 prototypes do not have it. See STK-CMP-002.

**STK-SHP-008** (`source_suggested_black_box_confirmed`, wire). `minecraft:damage`:

| Field | Saved form | Range | Absent | Wire form |
|-------|------------|-------|--------|-----------|
| `(value)` | int | `0..2147483647` | necessary | VarInt |

Limits: none. Equality: the two values are equal. Prototypes: the 84 prototypes that have
`minecraft:max_damage` have this component with the value 0 (STK-PRO-006). No other prototype has
it.

**STK-SHP-009** (`source_suggested_black_box_confirmed`, wire). `minecraft:unbreakable` has no
field. The saved form is the empty map `{}`. The wire form has no bytes. The reader of the saved
form accepts a map with keys and ignores each key. A value that is not a map is an error.
Equality: each two components of this type are equal. Prototypes: no prototype has this component.

**STK-SHP-010** (`source_suggested_black_box_confirmed`, wire). `minecraft:custom_name`:

| Field | Saved form | Range | Absent | Wire form |
|-------|------------|-------|--------|-----------|
| `(value)` | text | each text | necessary | one network NBT |

Limits: those of STK-SHP-004 only. A menu that renames a stack has a limit of its own. A document
for menus states it. Equality: as STK-SHP-004. Prototypes: no prototype has this component.

**STK-SHP-011** (`source_suggested_black_box_confirmed`, wire). `minecraft:item_name` has the
shape of `minecraft:custom_name` (STK-SHP-010). Prototypes: each prototype has this component.
Each value is a map with the one key `translate`. The string of that key is
`item.minecraft.<path>` or `block.minecraft.<path>`, and it is different for each item. An
implementation must read it from the file.

**STK-SHP-012** (`source_suggested_black_box_confirmed`, wire). `minecraft:item_model`:

| Field | Saved form | Range | Absent | Wire form |
|-------|------------|-------|--------|-----------|
| `(value)` | identifier | each identifier | necessary | String (32767) |

The identifier names an item model of a resource pack. No registry holds it, and no reader checks
that the item model exists. Limits: the wire string holds at most 32767 UTF-16 code units. A
longer string is a decode error. Equality: the two identifiers are equal. Prototypes: each
prototype has this component. For each of the 1686 items, the value is the identifier of the item.

**STK-SHP-013** (`source_suggested_black_box_confirmed`, wire). `minecraft:lore`:

| Field | Saved form | Range | Absent | Wire form |
|-------|------------|-------|--------|-----------|
| `(value)` | a list of text | 0 to 256 elements | necessary | the number of elements, then each text as one network NBT |

Limits: 256 elements. A saved form with more elements is not a valid saved form. A wire form with
a number larger than 256 is a decode error. No reader removes the elements past the limit.
Equality: the two lists have equal elements in the same order. Prototypes: each prototype has
this component with the empty list `[]`.

**STK-SHP-014** (`source_suggested_black_box_confirmed`, wire). `minecraft:rarity`:

| Field | Saved form | Range | Absent | Wire form |
|-------|------------|-------|--------|-----------|
| `(value)` | name of a list | `common` 0, `uncommon` 1, `rare` 2, `epic` 3 | necessary | VarInt: the id |

Limits: none. Equality: the two names are equal. Prototypes: each prototype has this component.
The value is `common` for 1570 prototypes, `uncommon` for 79, `epic` for 19 and `rare` for 18. An
implementation must read the value from the file. It must not assume `common`.

**STK-SHP-015** (`source_suggested_black_box_confirmed`, wire). `minecraft:enchantments` is a map
from an enchantment to a level:

| Field | Saved form | Range | Absent | Wire form |
|-------|------------|-------|--------|-----------|
| `(value)` | a map | no limit on the number of keys | necessary | the number of entries, then the entries |
| each key | entry of the registry `minecraft:enchantment` | each entry | | VarInt: the numeric id |
| each value | int | `1..255` | | VarInt, `1..255` |

`minecraft:enchantment` is a data-pack registry. The numeric id is the id that the server sent
for this connection (`registry.md`). The saved form does not accept an enchantment that is
written in place as a map. Limits: none on the number of entries. The reader of the wire form
gives a decode error for a level out of `1..255`. A writer must not write the level 0, because
that component has no saved form. A writer must not write one enchantment two times. The order of
the entries in the wire form is the choice of the writer.

The wire form of the map is a VarInt with the number of entries, then each entry. An entry is the
numeric id of the enchantment as a VarInt, then the level as a VarInt. The numeric id has no
offset of 1, and the wire form has no inline enchantment. This is different from a referenced
value (STK-SHP-033). For example, `{"minecraft:sharpness":5}` has the wire form `01 21 05`, because
`minecraft:sharpness` has the numeric id 33 in the vanilla registry. The level 255 is `FF01`. The
empty map is `00`. The saved form in NBT is a Compound tag with an Int tag for each level. The
hash node is a map node. Each key is a string node with the namespace, and each level is an int
node.

The reference reader of the wire form accepts the level 0. Deviation D5 records that behaviour.
The reference reader also accepts one enchantment two times, and the level of the last entry
wins. In the saved form, two keys that name one enchantment are an error. For example, a map with
`sharpness` and `minecraft:sharpness` is not a valid saved form. One JSON key that occurs two times
is not such a case (STK-SHP-082). Experiment E30 confirms these two
statements with `minecraft:stored_enchantments`, which has the same readers (STK-SHP-060).
Equality: the two maps have the same enchantments with the same levels. The order has no effect.
Prototypes: each prototype has this component with the empty map `{}`.

**STK-SHP-016** (`source_suggested_black_box_confirmed`, wire). `minecraft:attribute_modifiers`
is a list of entries. The saved form is a list of maps. The wire form is the number of entries,
then each entry. Each entry has these fields:

| Field | Saved form | Range | Absent | Wire form |
|-------|------------|-------|--------|-----------|
| `type` | entry of the registry `minecraft:attribute` | each entry | necessary | VarInt: the numeric id |
| `id` | identifier | each identifier | necessary | String (32767) |
| `amount` | double | each double | necessary | 8 bytes |
| `operation` | name of the list "operation" | STK-SHP-003 | necessary | VarInt: the id |
| `slot` | name of the list "slot group" | STK-SHP-003 | `any` | VarInt: the id |
| `display` | a map (below) | below | `{type:"default"}` | below |

The map `display` has these fields:

| Field | Saved form | Range | Absent | Wire form |
|-------|------------|-------|--------|-----------|
| `type` | name of the list "display type" | STK-SHP-003 | necessary | VarInt: the id |
| `value` | text | each text | necessary when `type` is `override`; not read for the other types | one network NBT, only when the id is 2 |

`minecraft:attribute` is a static registry. `id` names the modifier and is not an entry of a
registry. Limits: none on the number of entries. Equality: the two lists have equal entries in
the same order. Two entries are equal when each field is equal. `amount` is equal as STK-EQ-005
states. Prototypes: each prototype has this component. The value is the empty list `[]` for 1593
prototypes. The other 93 prototypes have 1 to 3 entries. No prototype has `slot` `any` or a
display of the type `override`.

**STK-SHP-017** (`source_suggested`, wire). `minecraft:tooltip_display`:

| Field | Saved form | Range | Absent | Wire form |
|-------|------------|-------|--------|-----------|
| `split_lines` | boolean | `false`, `true` | `true` | one byte |
| `hide_tooltip` | boolean | `false`, `true` | `false` | one byte |
| `hidden_components` | a list of entries of the registry `minecraft:data_component_type` | each component type, also one that is not a saved type | the empty list | the number of elements, then each type id as a VarInt |

The wire form has the fields in the order `split_lines`, `hide_tooltip`, `hidden_components`. The
saved form is a map with the same names. When `split_lines` is `false`, the client does not wrap
a line of the tooltip of the stack to a width of 170 pixels. Each line of the tooltip stays on one
row. When it is `true`, the client wraps each line to that width.

`hidden_components` is a set that keeps the order of its elements. A reader of each format drops
an element that occurred before in the list. The writers write the elements in the order of the
set. The hash uses that order (STK-HSH-005). Limits: none on the number of elements. Equality:
the two values of `split_lines` are equal, the two values of `hide_tooltip` are equal, and the two sets have the same elements. The order of
the elements has no effect on equality. This is an exception to STK-PAT-007. Prototypes: each
prototype has this component with the empty map `{}`. A prototype has no `split_lines`.

**STK-SHP-018** (`source_suggested_black_box_confirmed`, wire). `minecraft:repair_cost`:

| Field | Saved form | Range | Absent | Wire form |
|-------|------------|-------|--------|-----------|
| `(value)` | int | `0..2147483647` | necessary | VarInt |

Limits: none. Equality: the two values are equal. Prototypes: each prototype has this component
with the value 0.

**STK-SHP-019** (`source_suggested_black_box_confirmed`, wire). `minecraft:food`:

| Field | Saved form | Range | Absent | Wire form |
|-------|------------|-------|--------|-----------|
| `nutrition` | int | `0..2147483647` | necessary | VarInt |
| `saturation` | float | each float | necessary | 4 bytes |
| `can_always_eat` | boolean | `false`, `true` | `false` | one byte |

Limits: none. Equality: each field is equal. `saturation` is equal as STK-EQ-005 states.
Prototypes: 44 prototypes have this component. The other 1642 prototypes do not have it. 5 of the
44 have `can_always_eat`. The saved `saturation` is a float, for example `1.8000001`. An
implementation must not read it through a double that it rounds again.

**STK-SHP-020** (`source_suggested_black_box_confirmed`, wire). `minecraft:tool`:

| Field | Saved form | Range | Absent | Wire form |
|-------|------------|-------|--------|-----------|
| `rules` | a list of maps (below) | no limit on the length | necessary | the number of rules, then each rule |
| `default_mining_speed` | float | each float | `1.0` | 4 bytes |
| `damage_per_block` | int | `0..2147483647` | `1` | VarInt |
| `can_destroy_blocks_in_creative` | boolean | `false`, `true` | `true` | one byte |

Each rule has these fields:

| Field | Saved form | Range | Absent | Wire form |
|-------|------------|-------|--------|-----------|
| `blocks` | a block set (below) | below | necessary | below |
| `speed` | float | larger than 0, at most `3.4028235e38` | no value | one boolean byte, then 4 bytes when the byte is `01` |
| `correct_for_drops` | boolean | `false`, `true` | no value | one boolean byte, then one byte when the first byte is `01` |

The range of `speed` excludes `0.0`, `-0.0`, each infinity and each NaN. A rule with no `speed`
does not set a speed. That is different from each number. A block set is a tag or a list of
entries of the registry `minecraft:block`:

| Block set | Saved form | Wire form |
|-----------|------------|-----------|
| a tag | the string `#<identifier of the tag>` | VarInt 0, then the identifier of the tag as String (32767) |
| a list of `n` blocks | a list of identifiers; one string when `n` is 1 | VarInt `n + 1`, then `n` numeric ids as VarInt |

The reader of the saved form accepts a list of one identifier and one string for one block. The
writer writes one string. A tag that does not exist is an error in each format (STK-SHP-077). Limits: none on
the number of rules or of blocks. Equality: each field is equal, and the two lists of rules have
equal rules in the same order. The two float fields are equal as STK-EQ-005 states. Two block sets
are equal when they are the same tag. They are also equal when they are lists with the same blocks
in the same order. A tag is not equal to a list. Prototypes: 38 prototypes have this component.
The other 1648 prototypes do not have it. 29 of the 38 have only the key `rules`.

### 8.2 Shapes of the map and profile types

This section states the shape of 3 more component types. STK-SHP-001 to STK-SHP-005 apply to each
rule of this section. The fixture `item_records` has the cases `map_dec_*` and `profile_*`, which
confirm the forms of this section. The fixture `item_plain` has the cases of experiment E26.

**STK-SHP-021** (`source_suggested_black_box_confirmed`, wire). `minecraft:map_id`:

| Field | Saved form | Range | Absent | Wire form |
|-------|------------|-------|--------|-----------|
| `(value)` | int | each int | necessary | VarInt |

The value is the number of a map. A negative number is valid: the fixture `item_plain` has the
case `-1`. Limits: none. Equality: the two values are equal. Prototypes: no prototype has this
component.

**STK-SHP-022** (`source_suggested_black_box_confirmed`, wire). `minecraft:map_decorations` is a
map from a key to a decoration entry:

| Field | Saved form | Range | Absent | Wire form |
|-------|------------|-------|--------|-----------|
| `(value)` | a map | no limit on the number of keys | necessary | one network NBT of the saved form |
| each key | string | each string, also the empty string | | a key of the NBT |
| each value | a decoration entry (below) | below | | a Compound tag of the NBT |

Each decoration entry is a map with these fields:

| Field | Saved form | Range | Absent | Wire form |
|-------|------------|-------|--------|-----------|
| `type` | entry of the registry `minecraft:map_decoration_type` | each entry | necessary | String tag: the identifier |
| `x` | double | each double | necessary | Double tag |
| `z` | double | each double | necessary | Double tag |
| `rotation` | float | each float | necessary | Float tag |

`minecraft:map_decoration_type` is a static registry. The wire form is the saved form as one
network NBT (STK-TYP-003). Thus `type` is an identifier on the wire, not a numeric id. The reader of
the wire form gives a decode error when the NBT is not a valid saved form. The limits of the network
NBT of STK-SHP-004 apply.

The order of the keys of each compound in the NBT is unspecified (experiment E26). The vanilla
client reads the NBT as a map, and the hash sorts the keys (STK-HSH-006). Thus a parity test of
the wire form must compare the decoded trees, not the bytes.

The reader of the saved form ignores a key of a decoration entry that the table does not list
(STK-SHP-001). An entry that is not valid makes the whole value not valid. An identifier that
names no decoration type is an error. `x` and `z` are a position in the world, in blocks.
`rotation` is an angle in degrees. Another document states how a map shows the entries.

Limits: none on the number of entries. Equality: the two maps have the same keys, and the entries
of each key are equal. Two entries are equal when each field is equal. `x`, `z` and `rotation` are
equal as STK-EQ-005 states. Prototypes: 17 prototypes have this component with the empty map `{}`.
The other 1669 prototypes do not have it.

**STK-SHP-023** (`source_suggested_black_box_confirmed`, wire). `minecraft:profile` holds a player
profile and a skin patch. The player profile has one of two forms:

- A full profile has a UUID, a player name and a list of properties.
- A partial profile has an optional player name, an optional UUID and a list of properties.

The skin patch has four optional fields: `texture`, `cape`, `elytra` and `model`. The saved form
does not state the form of the profile. The reader of the saved form selects the form
(STK-SHP-024). The wire form states the form in its first byte (STK-SHP-026).

**STK-SHP-024** (`source_suggested_black_box_confirmed`, wire). The saved form of
`minecraft:profile` is a map, or one string. The map has these fields:

| Field | Saved form | Range | Absent | Wire form |
|-------|------------|-------|--------|-----------|
| `id` | UUID (below) | each UUID | necessary in the full profile; no value in the partial profile | STK-SHP-026 |
| `name` | player name | each player name | necessary in the full profile; no value in the partial profile | STK-SHP-026 |
| `properties` | a list of properties (STK-SHP-025) | STK-SHP-025 | the empty list | STK-SHP-026 |
| `texture` | identifier | each identifier | no value | STK-SHP-026 |
| `cape` | identifier | each identifier | no value | STK-SHP-026 |
| `elytra` | identifier | each identifier | no value | STK-SHP-026 |
| `model` | a name: `wide` or `slim` | `wide`, `slim` | no value | STK-SHP-026 |

The two forms that the table uses are:

| Form | Saved form in NBT | Saved form in JSON | Hash node |
|------|-------------------|--------------------|-----------|
| UUID | Int Array tag with 4 elements | a list of 4 numbers | int array |
| player name | String tag | string | string |

The 4 ints of a UUID are the 128 bits of the UUID, most significant int first. The reader of the
saved form in NBT also accepts a List tag, a Byte Array tag or a Long Array tag of 4 numbers. It
converts each number as STK-SHP-002 states for an int. A list with more or fewer than 4 elements
is an error. A string, for example a UUID with hyphens, is an error.

A player name has 0 to 16 UTF-16 code units. Each code unit is in the range `U+0021..U+007E`.
Thus the empty string is valid, and a space or a letter outside ASCII is an error. No reader
changes the case of a player name.

The identifiers of `texture`, `cape` and `elytra` name textures of a resource pack. No registry
holds them, and no reader checks that the texture exists. The name of `model` is compared
exactly. Each other string of `model` is an error.

The reader of the saved form gives the component in this way:

1. When the value is a string, the string must be a player name. The result is a partial profile
   with that name and with no other field.
2. When the value is a map, each field of the table that is present must be valid. Else the
   value is an error.
3. When the map has both `id` and `name`, the result is a full profile. Else the result is a
   partial profile.
4. A value that is not a string or a map is an error.

The reader ignores a key that the table does not list (STK-SHP-001). The writer always writes the
map. It writes `id` and `name` when the profile has them. It omits `properties` when the list is
empty. It writes each field of the skin patch that has a value. A partial profile with both a name
and a UUID has the same saved form as a full profile with the same values. The reader of that saved
form gives the full profile.

Limits: those of the table and of STK-SHP-025. Prototypes: no prototype has this component.
Experiment E26 confirms these statements:

- the string form and the empty name;
- a UUID of numbers that are not ints;
- a full profile without properties;
- the same saved form for a partial profile with a name and a UUID.

**STK-SHP-025** (`source_suggested_black_box_confirmed`, wire). A property has these fields:

| Field | Saved form | Range | Absent | Wire form |
|-------|------------|-------|--------|-----------|
| `name` | string | 0 to 64 UTF-16 code units | necessary | String (64) |
| `value` | string | 0 to 32767 UTF-16 code units | necessary | String (32767) |
| `signature` | string | 0 to 1024 UTF-16 code units | no value | Boolean, then String (1024) when the Boolean is `01` |

The saved form of the list of properties has two forms:

- The list form is a list of maps with the fields of the table. The list has at most 16 elements.
- The map form is a map from a property name to a list of strings. Each string gives a property
  with that name, that value and no signature. The map has at most 16 keys.

The reader takes the map form when the value is a map, and the list form when the value is a list.
Each other value is an error. The writer always writes the list form. It omits `signature` when
the property has no signature.

A profile always holds its properties in property groups. The groups are in the order of the
first property of each name. In a group, the properties keep the order of the input. Each reader
puts the properties in this order. A profile from a lookup and a profile that a user of the library
makes also have this order. Thus the input `x=1, textures=t, x=2` gives the list
`x=1, x=2, textures=t`. The order of the groups from the map form is unspecified. A parity test
must not compare it.

The writer of each format and the hash take the properties in the order of the profile. Thus the
order of the groups has an effect on the saved form, on the wire form and on the hash. Two equal
profiles (STK-SHP-027) can have different saved forms and different hashes. The saved form and the
hash of a profile come only from that profile. This is deviation D7.

The reader of the map form must apply the limits of the list form to the result. The result has at
most 16 properties in total, and each name and each value is in the range of the table. This is
deviation D6. Experiment E26 confirms the statements on the order, on the map form and on the
hash.

**STK-SHP-026** (`source_suggested_black_box_confirmed`, wire). The wire form of
`minecraft:profile` is its own binary form. It has these parts, in this order:

| Part | Wire form | Condition |
|------|-----------|-----------|
| form | Boolean: `01` for a full profile, `00` for a partial profile | always |
| UUID | UUID | full profile |
| name | String (16) | full profile |
| name present | Boolean | partial profile |
| name | String (16) | partial profile, name present is `01` |
| UUID present | Boolean | partial profile |
| UUID | UUID | partial profile, UUID present is `01` |
| number of properties, `P` | VarInt, at most 16 | always |
| properties | `P` times: `name`, `value` and `signature` as STK-SHP-025 states | always |
| texture present | Boolean | always |
| texture | Identifier | texture present is `01` |
| cape present | Boolean | always |
| cape | Identifier | cape present is `01` |
| elytra present | Boolean | always |
| elytra | Identifier | elytra present is `01` |
| model present | Boolean | always |
| model | Boolean: `01` for `slim`, `00` for `wide` | model present is `01` |

Boolean, String (n), UUID and Identifier have the forms of `login.md`, section 0.2. Let the saved
UUID have the ints `a`, `b`, `c` and `d` (STK-SHP-024). Its wire form is `a`, `b`, `c` and `d` in
that order, each as 4 bytes, big-endian. A number of properties larger than 16 is a decode error. A
string longer than its limit is a decode error. The reader of the wire form does not check the code
units of a name. A name that is not a player name has no valid saved form, so STK-NET-009 applies.

For example, the partial profile with only the UUID of the ints `1, 2, 3, 4` has the wire form
`00 00 01 00000001 00000002 00000003 00000004 00 00 00 00 00`.

**STK-SHP-027** (`source_suggested_black_box_confirmed`, semantic). Two components of
`minecraft:profile` are equal when each of these conditions is true:

- They have the same form: full profile or partial profile.
- They have the same name, or no name. The comparison does not ignore case. The inherited
  requirement "Name case" of `README.md` applies to a lookup of a player, not to the equality of
  this component. Equality decides if two stacks can merge (STK-EQ-004).
- They have the same UUID, or no UUID.
- Their property groups have the same names. For each name, the two groups have equal properties
  in the same order. Two properties are equal when their values are equal and their signatures
  are equal or both absent.
- Each field of the skin patch is equal, or absent in both.

The order of the groups has no effect on equality. The form has an effect on equality, also when
the saved forms are equal. These two statements are an exception to STK-PAT-007.

Thus the profiles with the properties `x=1, textures=t` and `textures=t, x=1` are equal. Their
saved forms and their hashes are different (STK-SHP-025). Two stacks with these two profiles can
merge. A hashed stack with the hash of one profile does not match a stack with the other profile
(STK-HSH-003). Experiment E26 confirms the order of the groups, the order in a group, the case of
the name, the signature, the skin patch and the form.

A dynamic profile is a partial profile with no property and with exactly one of a name and a UUID.
No format records that a profile is dynamic. The game can replace a dynamic profile with the
result of a lookup by the name or the UUID. Another document states when the game does that lookup.
The vanilla client shows the tooltip line with the translation key `component.profile.dynamic`, in
gray, for a dynamic profile.

### 8.3 Shape of the equipment type

This section states the shape of one more component type. STK-SHP-001 to STK-SHP-005 apply to each
rule of this section. The fixture `item_registry_refs` has 5 cases of `minecraft:equippable`. Each
case has the JSON, the NBT, the wire form and the hash that the game wrote. The fixture `item_plain`
has the 4 cases of `minecraft:equippable` of experiment E27.

**STK-SHP-028** (`source_suggested_black_box_confirmed`, wire). `minecraft:equippable`:

| Field | Saved form | Range | Absent | Wire form |
|-------|------------|-------|--------|-----------|
| `slot` | name of the list "equipment slot" | `mainhand` 0, `feet` 1, `legs` 2, `chest` 3, `head` 4, `offhand` 5, `body` 6, `saddle` 7 | necessary | VarInt: the id |
| `equip_sound` | a sound event (STK-SHP-029) | STK-SHP-029 | no value | one boolean byte, then the sound event when the byte is `01` |
| `asset_id` | identifier | each identifier | no value | one boolean byte, then String (32767) when the byte is `01` |
| `camera_overlay` | identifier | each identifier | no value | one boolean byte, then String (32767) when the byte is `01` |
| `allowed_entities` | an entity type set (STK-SHP-030) | STK-SHP-030 | no value | one boolean byte, then the entity type set when the byte is `01` |
| `dispensable` | boolean | `false`, `true` | `true` | one byte |
| `swappable` | boolean | `false`, `true` | `true` | one byte |
| `damage_on_hurt` | boolean | `false`, `true` | `true` | one byte |
| `equip_on_interact` | boolean | `false`, `true` | `false` | one byte |
| `can_be_sheared` | boolean | `false`, `true` | `false` | one byte |
| `shearing_sound` | a sound event (STK-SHP-029) | STK-SHP-029 | no value | one boolean byte, then the sound event when the byte is `01` |

The list "equipment slot" is not the list "slot group" of STK-SHP-003. Its ids are also not the
slot ids of the packet `set_equipment` (`client-entities.md`, CENTS-EQUIP-001). For example,
`offhand` has the id 5 in this component and the id 1 in that packet.

A field with "no value" has no default. When `equip_sound` or `shearing_sound` has no value, the
item has no sound for that action. The absence does not select a sound of the game. Each
prototype has both sounds in its file, and an implementation must read them from the file.

`asset_id` names an equipment asset of a resource pack. `camera_overlay` names a texture of a
resource pack. No registry holds them, and no reader checks that they exist.

The fields have the purposes below. Other documents state the behaviour.

- `slot`: the equipment slot that the item goes into.
- `equip_sound`: the sound when an entity equips the item.
- `asset_id`: the model of the item on the wearer (`client-entities.md`, CENTS-EQUIP-001).
- `camera_overlay`: the texture over the view of a player who wears the item.
- `allowed_entities`: the entity types that can equip the item (STK-SHP-031).
- `dispensable`: a dispenser can put the item on an entity.
- `swappable`: a use of the item swaps it with the stack of its equipment slot.
- `damage_on_hurt`: the item takes damage when the wearer gets hurt.
- `equip_on_interact`: a player can put the item on another entity with an interaction.
- `can_be_sheared`: shears can remove the item from the entity.
- `shearing_sound`: the sound when shears remove the item.

For example, the component `{"slot":"head"}` has the wire form `04 00 00 00 00 01 01 01 00 00 00`.
Its saved form has only the key `slot`, because each other field has its default or no value.

The hash takes the saved form that the writer writes (STK-HSH-004). The writer omits each field
with no value. It omits each boolean field whose value is equal to its default. Each boolean is a
boolean node. A sound event is a string node or a map node (STK-SHP-029). An entity type set is a
string node or a list node (STK-SHP-030).

Limits: none on the number of entity types. Each wire string holds at most 32767 UTF-16 code
units. A longer string is a decode error. Equality: each field is equal. Two fields with no value
are equal. A field with no value is not equal to a field with a value. STK-SHP-029 states the
equality of two sound events, and STK-SHP-030 states the equality of two entity type sets.

Prototypes: 84 prototypes have this component. The other 1602 prototypes do not have it. The
`slot` is `body` for 44 prototypes, `head` for 16, `chest` for 8, `feet` for 7, `legs` for 7,
`saddle` for 1 and `offhand` for 1. The item with the slot `offhand` is `minecraft:shield`. Each of
the 84 prototypes has `equip_sound` and `shearing_sound` as a reference to an entry. 75 have
`asset_id`, 45 have `allowed_entities` and 1 has `camera_overlay`. No prototype has
`dispensable`. 9 have `swappable` with `false`, 12 have `damage_on_hurt` with `false`, 22 have
`equip_on_interact` with `true` and 45 have `can_be_sheared` with `true`.

**STK-SHP-029** (`source_suggested_black_box_confirmed`, wire). A sound event is a reference to an
entry of the registry `minecraft:sound_event`, or an inline sound event. An inline sound event has
these fields:

| Field | Saved form | Range | Absent | Wire form |
|-------|------------|-------|--------|-----------|
| `sound_id` | identifier | each identifier | necessary | String (32767) |
| `range` | float | each float | no value | one boolean byte, then 4 bytes when the byte is `01` |

The two kinds of a sound event have these forms:

| Sound event | Saved form | Wire form |
|-------------|------------|-----------|
| a reference | the identifier of the entry, as a string | VarInt: the numeric id of the entry plus 1 |
| an inline sound event | a map with the fields above | VarInt 0, then the fields above |

`minecraft:sound_event` is a static registry. `assets/mcrs/reports/registries.json` gives the
numeric ids. `sound_id` names a sound of a resource pack. No reader checks that the sound exists.

The readers apply these statements:

- The reader of the saved form reads a string as a reference. A string that names no entry is an
  error. The reader does not read such a string as an inline sound event. A string that is not an
  identifier is an error.
- The reader of the saved form reads a map as an inline sound event.
- The reader of the saved form reads a `range` that is not a valid float (STK-SHP-002) as no
  value. The inline sound event stays valid. For example, a string, a list and a map give no
  value. The string `"2.5"` also gives no value. This is an exception to STK-SHP-001. Experiment
  E27 confirms this statement.
- The reader of the wire form reads the VarInt 0 as an inline sound event. It reads each other
  number `n` as the entry with the numeric id `n - 1`. A number that names no entry is a decode
  error.

The writer writes a reference as the identifier of the entry, and an inline sound event as the
map. It omits `range` when `range` has no value.

For example, the reference `minecraft:item.armor.equip_iron` has the numeric id 52 and the wire
form `35`. The inline sound event `{"sound_id":"mcrs:snip","range":3.5}` has the wire form
`00 09 6D6372733A736E6970 01 40600000`.

Equality: two references are equal when they name the same entry. Two inline sound events are
equal when their `sound_id` values are equal and their `range` values are equal or absent in both.
`range` is equal as STK-EQ-005 states. A reference is not equal to an inline sound event, also when
the identifier of the entry is equal to `sound_id`.

**STK-SHP-030** (`source_suggested_black_box_confirmed`, wire). An entity type set is a tag or a
list of entries of the registry `minecraft:entity_type`. It has the form of the block set of
STK-SHP-020:

| Entity type set | Saved form | Wire form |
|-----------------|------------|-----------|
| a tag | the string `#<identifier of the tag>` | VarInt 0, then the identifier of the tag as String (32767) |
| a list of `n` entity types | a list of identifiers; one string when `n` is 1 | VarInt `n + 1`, then `n` numeric ids as VarInt |

`minecraft:entity_type` is a static registry. The tag is a tag of that registry. The reader of the
saved form accepts a list of one identifier and one string for one entity type. The writer writes
one string for one entity type, and a list for each other number. Thus the empty list is `[]`. A
tag that does not exist is an error in each format (STK-SHP-077). An identifier or a numeric id that names no
entity type is an error in each format. A list keeps the order of its elements, and an element can
occur two times.

For example, the list of `minecraft:zombie` (id 156) and `minecraft:pig` (id 103) has the wire
form `03 9C01 67`. The tag `minecraft:skeletons` has the wire form `00 13`, then the 19 bytes of
the string `minecraft:skeletons`.

No vanilla writer writes a first VarInt below 0. The reference reader reads such a VarInt as the
empty list. A reader of this project can give a decode error instead. The statement on the
reference reader has the provenance `source_suggested`.

Limits: none on the number of entity types. Equality: two tags are equal when they are the same
tag. Two lists are equal when they have the same entity types in the same order. A tag is not
equal to a list, also when the tag has the same members.

**STK-SHP-031** (`source_suggested`, semantic). An entity type set contains an entity type when one
of these conditions is true:

- The set is a list, and an element of the list is that entity type.
- The set is a tag, and the entity type is a member of that tag. The members are the resolved
  members of the tag (`registry.md`, REG-TAG-005) at the time of the test.

The empty list contains no entity type. A stack keeps its tag after a reload, and the test then
uses the new members of the tag (`registry.md`, REG-RELOAD-003). Thus a data pack can change the
result of the test. The vanilla client makes the same test with the tags of the last
`update_tags` packet.

When a component of `minecraft:equippable` has no `allowed_entities`, each entity type can equip
the item. The empty list is different: no entity type can equip the item.

### 8.4 Shapes of the colour, effect, trim, potion, instrument and data types

This section states the shape of 11 more component types. STK-SHP-001 to STK-SHP-005 apply to each
rule of this section. STK-SHP-032 to STK-SHP-034 state the forms that more than one rule uses. The
fixture `item_holders` has the cases `trim_*` and `instrument_*`. The fixture `item_records` has the
cases `cmd_*`, `block_state_*` and `lodestone_*`. The fixture `item_registry_refs` has samples of
`minecraft:potion_contents` and `minecraft:suspicious_stew_effects`. The fixture `item_plain` has
the cases of experiment E28. Each case has the JSON, the NBT, the wire form and the hash that the
game wrote.

STK-SHP-063 also states the colour of a value of `minecraft:potion_contents`.

**STK-SHP-032** (`source_suggested_black_box_confirmed`, wire). The rules of this section use these
forms in addition to the forms of STK-SHP-002:

| Form | Saved form in NBT | Saved form in JSON | Hash node | Wire form |
|------|-------------------|--------------------|-----------|-----------|
| string | String tag | string | string | String (32767) of `login.md`, section 0.2 |
| int of 4 bytes | as int | as int | int | 4 bytes, two's complement, big-endian |
| colour | Int tag | number | int | 4 bytes, two's complement, big-endian |
| integer colour | Int tag | number | int | 4 bytes, two's complement, big-endian |
| list of X | List tag of the NBT of X | array | list | VarInt: the number of elements, then each element in the wire form of X |

A string has no limit in the saved form. A server must not send a string that is longer than
32767 UTF-16 code units (STK-SHP-005). An int of 4 bytes and a colour have the range of an int. In
JSON, the reader converts a number to an int as STK-SHP-002 states. Thus `2147483648` gives
`-2147483648`. In a data pack file, a colour is a colour place of REG-FLD-007.

An integer colour is a colour that has only the integer form. Its reader does not accept the list
of 3 numbers. In a data pack file, an integer colour is a colour place of REG-FLD-007. Elsewhere,
its reader converts a number as for a colour. Provenance: `design`. Kind: semantic.

A colour is an int with 4 channels of 8 bits. Alpha is in the bits 24 to 31, and red is in the
bits 16 to 23. Green is in the bits 8 to 15, and blue is in the bits 0 to 7. The reader of the saved form also
accepts a list of exactly 3 numbers: red, green and blue. It reads each number as a float
(STK-SHP-002). It then makes the colour as follows:

1. Multiply each float by 255 in float arithmetic.
2. Round each product down to an int. A product out of the int range gives the nearest limit. A
   NaN gives 0.
3. Keep the low 8 bits of each int as the channel.
4. Set the alpha channel to 255.

A list with more or fewer than 3 elements is an error. A map is an error. The writer always writes
the int. For example, `[1.0,0.5,0.0]` gives `-33024` (`FFFF7F00`), and `[2.0,-0.1,0.5]` gives
`-72065` (`FFFEE67F`). Equality: two colours are equal when the two ints are equal.

**STK-SHP-033** (`source_suggested_black_box_confirmed`, wire). A referenced value of a registry is
a reference to an entry of that registry, or an inline value. The rule of a component states the
registry and the fields of the inline value. The two kinds have these forms:

| Kind | Saved form | Hash node | Wire form |
|------|------------|-----------|-----------|
| a reference | the identifier of the entry, as a string | string | VarInt: the numeric id of the entry plus 1 |
| an inline value | a map with the fields of the inline value | map | VarInt 0, then the fields of the inline value |

The numeric id of an entry of a data-pack registry is the id that the server sent for this
connection (`registry.md`). The readers, the writer and the equality of a referenced value follow the
statements of STK-SHP-029 for a sound event. A sound event is the referenced value of the registry
`minecraft:sound_event`. For example, the reader of the saved form reads a string as a reference.
A string that names no entry is an error.

**STK-SHP-034** (`source_suggested_black_box_confirmed`, wire). An effect instance is a status
effect with its details. `status-effects.md` defines the effect kinds, the amplifier and the
duration. An effect instance has these fields:

| Field | Saved form | Range | Absent | Wire form |
|-------|------------|-------|--------|-----------|
| `id` | entry of the registry `minecraft:mob_effect` | each entry | necessary | VarInt: the numeric id |
| `amplifier` | unsigned byte (below) | each int | 0 | VarInt |
| `duration` | int | each int | 0 | VarInt |
| `ambient` | boolean | `false`, `true` | `false` | one byte |
| `show_particles` | boolean | `false`, `true` | `true` | one byte |
| `show_icon` | boolean | `false`, `true` | the value of `show_particles` | one byte |
| `hidden_effect` | a hidden effect (below) | below | no value | one boolean byte, then the hidden effect when the byte is `01` |

`minecraft:mob_effect` is a static registry. `assets/mcrs/reports/registries.json` gives the
numeric ids. The duration `-1` is an infinite duration.

The unsigned byte has these forms:

- The reader of the saved form reads an int (STK-SHP-002). It keeps the low 8 bits as a number in
  `0..255`. Thus `256` gives 0, `300` gives 44 and `-1` gives 255. No int is an error.
- The writer of NBT writes a Byte tag with the same 8 bits. The writer of JSON writes the signed
  value of that byte. Thus 255 is `-1b` in NBT and `-1` in JSON.
- The hash node is a byte node with the same 8 bits.
- The writer of the wire form writes the number in `0..255`. The reader of the wire form changes a
  number out of `0..255` to the nearest limit. Thus `256` and `300` give 255, and `-1` gives 0.
  Experiment E35 confirms this statement. The reader of `flight_duration` (STK-SHP-058) is
  different.

The writer of the saved form always writes `show_icon`, because the shape file gives it
`write: always` (STK-SHP-065). It omits each other field whose value is equal to its default.

A hidden effect has the fields of the table without `id`. Its effect kind is the `id` of the
effect instance that holds it. A hidden effect can hold a hidden effect. The rules put no limit on
the depth.

Equality: two effect instances are equal when each field is equal. The reference does not compare
`hidden_effect`. Deviation D8 records that behaviour.

**STK-SHP-035** (`source_suggested_black_box_confirmed`, wire). `minecraft:dyed_color`:

| Field | Saved form | Range | Absent | Wire form |
|-------|------------|-------|--------|-----------|
| `(value)` | colour (STK-SHP-032) | each int | necessary | 4 bytes |

For example, 16711680 has the wire form `00FF0000`. Limits: none. Equality: as STK-SHP-032.
Prototypes: no prototype has this component.

**STK-SHP-036** (`source_suggested_black_box_confirmed`, wire). `minecraft:custom_model_data`:

| Field | Saved form | Range | Absent | Wire form |
|-------|------------|-------|--------|-----------|
| `floats` | list of float | each float | the empty list | list of 4 bytes |
| `flags` | list of boolean | `false`, `true` | the empty list | list of one byte |
| `strings` | list of string | each string | the empty list | list of String (32767) |
| `colors` | list of colour (STK-SHP-032) | each int | the empty list | list of 4 bytes |

Each element of `colors` can be an int or a list of 3 numbers in the saved form. The writer
writes each colour as an int. Limits: none on the number of elements. Equality: the four lists are
equal, element by element, in order. Floats are equal as STK-EQ-005 states. Prototypes: no
prototype has this component.

**STK-SHP-037** (`source_suggested_black_box_confirmed`, wire). `minecraft:enchantment_glint_override`:

| Field | Saved form | Range | Absent | Wire form |
|-------|------------|-------|--------|-----------|
| `(value)` | boolean | `false`, `true` | necessary | one byte |

Limits: none. Equality: the two values are equal. Prototypes: 7 prototypes have this component,
each with `true`. The other 1679 prototypes do not have it.

**STK-SHP-038** (`source_suggested_black_box_confirmed`, wire). `minecraft:block_state` is a map
from the name of a block state property to a value:

| Field | Saved form | Range | Absent | Wire form |
|-------|------------|-------|--------|-----------|
| `(value)` | a map | no limit on the number of keys | necessary | VarInt: the number of entries, then the entries |
| each key | string | each string | | String (32767) |
| each value | string | each string | | String (32767) |

No reader checks that a block has the property or the value. Thus `{"no_such_property":"any
text"}` is valid. A value must be a string in the saved form. Thus `{"level":1}` and
`{"level":true}` are errors. The order of the entries in the wire form is the choice of the
writer. Thus a parity test of the wire form must compare the entries as a set. The reference
reader of the wire form accepts one key two times, and the value of the last entry wins. This
statement has the provenance `source_suggested`.

Limits: none on the number of entries. Equality: the two maps have the same keys, and each key
has the same value. The order has no effect. Prototypes: 12 prototypes have this component, each
with one key. The map `{"copper_golem_pose":"standing"}` occurs 8 times, `{"honey_level":"0"}` 2
times, `{"level":"15"}` 1 time and `{"mode":"start"}` 1 time.

**STK-SHP-039** (`source_suggested_black_box_confirmed`, wire). `minecraft:lodestone_tracker`:

| Field | Saved form | Range | Absent | Wire form |
|-------|------------|-------|--------|-----------|
| `target` | a global position (below) | below | no value | one boolean byte, then the global position when the byte is `01` |
| `tracked` | boolean | `false`, `true` | `true` | one byte |

A global position has these fields:

| Field | Saved form | Range | Absent | Wire form |
|-------|------------|-------|--------|-----------|
| `dimension` | identifier | each identifier | necessary | String (32767) |
| `pos` | block position (below) | 3 ints | necessary | a long of 8 bytes, big-endian (below) |

No reader checks that the dimension exists. A block position is 3 ints `x`, `y` and `z`, in this
order. Its saved form in NBT is an Int Array tag with 3 elements. In JSON, it is a list of 3
numbers. Its hash node is an int array. The reader of the saved form in NBT also accepts a List
tag, a Byte Array tag or a Long Array tag of 3 numbers. STK-SHP-024 states the same for a UUID. A list
with more or fewer than 3 elements is an error.

The wire form of a block position is one long, as `client-block-breaking.md`, CBK-PKT-001, states:
`x` in the bits 38 to 63, `z` in the bits 12 to 37 and `y` in the bits 0 to 11. The reference
writer keeps only the low bits of each coordinate. Thus `y` = 4096 gives 0 on the wire, and the
client gets another position. A server must not send a block position with `x` or `z` out of
`-33554432..33554431`, or `y` out of `-2048..2047` (STK-SHP-005).

For example, the position `[1,-2,3]` has the wire form `0000004000003FFE`. The value
`{"tracked":false}` has the wire form `00 00`. Limits: none. Equality: each field is equal. Two
targets with no value are equal. Prototypes: no prototype has this component.

**STK-SHP-040** (`source_suggested_black_box_confirmed`, wire). `minecraft:trim`:

| Field | Saved form | Range | Absent | Wire form |
|-------|------------|-------|--------|-----------|
| `material` | referenced value of the registry `minecraft:trim_material` (STK-SHP-033) | STK-SHP-033 | necessary | STK-SHP-033 |
| `pattern` | referenced value of the registry `minecraft:trim_pattern` (STK-SHP-033) | STK-SHP-033 | necessary | STK-SHP-033 |

`minecraft:trim_material` and `minecraft:trim_pattern` are data-pack registries. An inline trim
material has these fields:

| Field | Saved form | Range | Absent | Wire form |
|-------|------------|-------|--------|-----------|
| `palette_id` | identifier | each identifier | necessary | String (32767) |
| `description` | text (STK-SHP-004) | each text | necessary | one network NBT |

An inline trim pattern has these fields:

| Field | Saved form | Range | Absent | Wire form |
|-------|------------|-------|--------|-----------|
| `asset_id` | identifier | each identifier | necessary | String (32767) |
| `description` | text (STK-SHP-004) | each text | necessary | one network NBT |
| `decal` | boolean | `false`, `true` | `false` | one byte |

The writer of the saved form always writes `decal`, also when its value is `false`, because the
shape file gives it `write: always` (STK-SHP-065). `palette_id` and `asset_id` name assets of a
resource pack. No reader checks that the asset exists.

For example, the trim with the reference `minecraft:amethyst` (id 0) and the reference
`minecraft:coast` (id 1) has the wire form `01 02`. The inline material
`{"palette_id":"mcrs:pal","description":"Pal"}` has the wire form
`00 08 6D6372733A70616C 08 0003 50616C`. Limits: those of STK-SHP-004 only. Equality: each field is
equal (STK-SHP-033). Prototypes: no prototype has this component.

**STK-SHP-041** (`source_suggested_black_box_confirmed`, wire). `minecraft:potion_contents`:

| Field | Saved form | Range | Absent | Wire form |
|-------|------------|-------|--------|-----------|
| `potion` | entry of the registry `minecraft:potion` | each entry | no value | one boolean byte, then VarInt: the numeric id when the byte is `01` |
| `custom_color` | integer colour (STK-SHP-032) | each int | no value | one boolean byte, then 4 bytes when the byte is `01` |
| `custom_effects` | list of effect instance (STK-SHP-034) | STK-SHP-034 and STK-SHP-042 | the empty list | list of effect instance |
| `custom_name` | string | each string | no value | one boolean byte, then String (32767) when the byte is `01` |

`minecraft:potion` is a static registry. `assets/mcrs/reports/registries.json` gives the numeric
ids. The wire form of `potion` is the numeric id, not the numeric id plus 1. `custom_color` is an
integer colour: a list of 3 numbers is an error.

The reader of the saved form also accepts a string. It reads the string as the value with that
`potion` and with each other field absent. The writer always writes the map. For example,
`"minecraft:water"` gives `{"potion":"minecraft:water"}` and the wire form `01 00 00 00 00`.

Limits: none on the number of effects. Equality: each field is equal. The order of
`custom_effects` has an effect. Prototypes: 4 prototypes have this component with the empty map
`{}`. The other 1682 prototypes do not have it.

**STK-SHP-042** (`black_box_confirmed`, wire). The reader of the saved form of
`minecraft:potion_contents` ignores `hidden_effect` in each element of `custom_effects`. Thus the
saved form, the hash and the wire form of the value have no hidden effect. The reader of an effect
instance in `minecraft:consumable` keeps `hidden_effect`. Experiment E28 shows the two results for
one effect instance.

A writer of the wire form of `minecraft:potion_contents` must write `00` for `hidden_effect`. The
reader of the wire form reads a hidden effect, and this project then drops it. Reason: a value must
have the same saved form after a read from each format. The provenance of this paragraph is
`design`. What the vanilla client does with a hidden effect on the wire is not known (U4).

**STK-SHP-063** (`source_suggested_black_box_confirmed`, layout). The colour of a value
of `minecraft:potion_contents` depends on a default colour `D`. These steps give the colour:

1. When `custom_color` has a value, the colour is that value. The effects have no effect on the
   colour.
2. Else, take the effect instances of the potion that `potion` names, and each element of
   `custom_effects`. When `potion` has no value, take only `custom_effects`.
3. Remove each effect instance whose `show_particles` is `false`. Of the other fields, only `id`
   and `amplifier` have an effect on the colour.
4. When no effect instance remains, the colour is `D`.
5. Else, give each effect instance the weight `w` = amplifier + 1. The amplifier is in `0..255`
   (STK-SHP-034), thus `w` is in `1..256`.
6. For each effect instance, multiply the red, the green and the blue channel of its effect kind by
   `w`. Add the products of each channel. Add the weights to get the total weight `W`.
7. Divide each channel sum by `W`, and round the quotient down. Each result is in `0..255`.
8. The colour has these three channels and the alpha 255.

The order of the effect instances has no effect on the colour. Each sum is an exact integer
(deviation D15). Experiment E31 shows the steps for a set of values.

The colour of an effect kind is an RGB int: red in the bits 16 to 23, green in the bits 8 to 15
and blue in the bits 0 to 7. These files give the data of the steps:

- `assets/mcrs/registry_definition/mob_effect.json`: an object with one key for each effect kind.
  The value is `{"color": <int>}`, the RGB colour of the effect kind.
- `assets/mcrs/registry_definition/potion.json`: an object with one key for each entry of the
  registry `minecraft:potion`. The value is `{"effects": [...]}`, the effect instances of the
  potion. Each element has all the fields of STK-SHP-034 except `hidden_effect`.

The tint source `minecraft:potion` of an item model gives a colour to a stack:

- The field `default` of the tint source is `D`.
- When the stack has the effective component `minecraft:potion_contents`, the result is the colour
  of that component. Else, the result is `D`.
- The tint source then sets the alpha of the result to 255. Thus the alpha of `custom_color` and of
  `default` has no effect on the tint.

The vanilla resource pack uses this tint source in the item models of `minecraft:potion`,
`minecraft:splash_potion`, `minecraft:lingering_potion` and `minecraft:tipped_arrow`. Each of these
models has `default` `-13083194`, which is `FF385DC6`.

Examples, with `D` = `FF385DC6`. A tint is in hexadecimal ARGB, and the colour of an effect kind
is in hexadecimal RGB:

| Value | Effect instances that remain, with `w` | Sums of red, green, blue / `W` | Tint |
|-------|-----------------------------------------|--------------------------------|------|
| `{"potion":"minecraft:water"}` | none | none | `FF385DC6` |
| `{}` | none | none | `FF385DC6` |
| `{"potion":"minecraft:healing"}` | `instant_health` (`F82423`), 1 | 248, 36, 35 / 1 | `FFF82423` |
| `{"potion":"minecraft:strong_healing"}` | `instant_health` (`F82423`), 2 | 496, 72, 70 / 2 | `FFF82423` |
| `{"potion":"minecraft:night_vision"}` | `night_vision` (`C2FF66`), 1 | 194, 255, 102 / 1 | `FFC2FF66` |
| `{"potion":"minecraft:turtle_master"}` | `slowness` (`8BAFE0`), 4; `resistance` (`9146F0`), 3 | 991, 910, 1616 / 7 | `FF8D82E6` |
| `{"potion":"minecraft:strong_turtle_master"}` | `slowness` (`8BAFE0`), 6; `resistance` (`9146F0`), 4 | 1414, 1330, 2304 / 10 | `FF8D85E6` |
| `{"potion":"minecraft:night_vision","custom_effects":[{"id":"minecraft:speed","amplifier":1},{"id":"minecraft:poison","show_particles":false}]}` | `night_vision` (`C2FF66`), 1; `speed` (`33EBFF`), 2 | 296, 725, 612 / 3 | `FF62F1CC` |
| `{"custom_effects":[{"id":"minecraft:poison","show_particles":false}]}` | none | none | `FF385DC6` |
| `{"potion":"minecraft:healing","custom_color":16711680}` | not used | not used | `FFFF0000` |
| `{"custom_color":255}` | not used | not used | `FF0000FF` |

A stack of `minecraft:potion` without the effective component also gets `FF385DC6`.

**STK-SHP-043** (`source_suggested_black_box_confirmed`, wire). `minecraft:custom_data` is free
NBT. The game gives it no meaning:

| Field | Saved form | Range | Absent | Wire form |
|-------|------------|-------|--------|-----------|
| `(value)` | an NBT compound | each compound | necessary | one network NBT of the compound |

The value is a tree of NBT tags. A list of the tree can hold elements of different tag kinds
(`snbt.md`, SNBT-GR-003). The binary NBT of such a list follows `nbt.md`, NBT-LIST-004.
The saved form in NBT is the Compound tag. The reader of the saved form also accepts a string. It
reads the string as SNBT (`snbt.md`, SNBT-ARG-004). The result must be a compound. Thus `"{}"` gives
the empty compound, and `"[1,2]"` and `"{a:"` are errors. A number and a list are errors. The
writer always writes the compound, never the string.

The saved form in JSON has no tag kinds. The writer of JSON writes each number tag as a number and a
String tag as a string. It writes an array tag or a List tag as an array. The reader of JSON makes these
tags:

| JSON value | Tag |
|------------|-----|
| an integer number in the range of a long | the first of Byte, Short, Int and Long that holds the value |
| another number | Float, when a float holds the value exactly; else Double |
| `true`, `false` | Byte tag 1 or 0 |
| a string | String tag |
| an array | List tag |
| an object | Compound tag |

A number with a zero fraction, for example `1.0`, is an integer number. Thus a JSON round trip can
change the tag kinds. The writer of JSON writes a Float tag or a Double tag with a fraction, also
when the fraction is zero. Thus the Float tag `3.0f` gives `3.0`. For example, `{"n":true}` gives `{n:1b}`. The statements on JSON have the
provenance `source_suggested`, except the cases of experiment E28.

The hash node of each tag kind is the node of STK-HSH-005 with the same name. A Compound tag is a
map node, and a List tag is a list node. A list node holds the elements without the wrapper of
NBT-LIST-004. For example, `{mixed:[1b,"a",{}]}` has the hash 767856123. The wire form is the
network NBT of the compound, with the limits of STK-SHP-004.

Equality: two values are equal when their trees are equal, with the tag kinds. Thus `1b` and `1`
are not equal. Float tags and Double tags are equal as STK-EQ-006 states. Prototypes: no prototype
has this component.

`minecraft:bucket_entity_data` has the same shape as `minecraft:custom_data`. Each statement of
this rule applies to it. Thus its reader of the saved form accepts the SNBT string `"{a:1}"`, and
`"[1,2]"` and `1` are errors. Experiment E46 confirms these three cases. The game reads the value
as the entity in a bucket. Another document states that use.

**STK-SHP-044** (`source_suggested_black_box_confirmed`, wire). `minecraft:suspicious_stew_effects`
is a list of entries:

| Field | Saved form | Range | Absent | Wire form |
|-------|------------|-------|--------|-----------|
| `(value)` | list of entry (below) | each list | necessary | list of entry |

An entry has these fields:

| Field | Saved form | Range | Absent | Wire form |
|-------|------------|-------|--------|-----------|
| `id` | entry of the registry `minecraft:mob_effect` | each entry | necessary | VarInt: the numeric id |
| `duration` | int | each int | 160 | VarInt |

The reader of the saved form reads a `duration` that is not a valid int as 160. The entry stays
valid. For example, a string, `true` and `null` give 160. This is an exception to STK-SHP-001. A
negative duration and the duration 0 are valid, and the writer writes them. The writer omits the
duration 160.

For example, the list of `speed` with the duration 160 and `slowness` with the duration 200 has the
wire form `02 00 A001 01 C801`. Limits: none on the number of entries. Equality: the two lists have
equal entries in the same order. Prototypes: 1 prototype has this component with the empty list
`[]`.

**STK-SHP-045** (`source_suggested_black_box_confirmed`, wire). `minecraft:ominous_bottle_amplifier`:

| Field | Saved form | Range | Absent | Wire form |
|-------|------------|-------|--------|-----------|
| `(value)` | int | `0..4` | necessary | VarInt |

Limits: none. Equality: the two values are equal. Prototypes: 1 prototype has this component with
the value 0.

**STK-SHP-046** (`source_suggested_black_box_confirmed`, wire). `minecraft:instrument`:

| Field | Saved form | Range | Absent | Wire form |
|-------|------------|-------|--------|-----------|
| `(value)` | referenced value of the registry `minecraft:instrument` (STK-SHP-033) | STK-SHP-033 | necessary | STK-SHP-033 |

`minecraft:instrument` is a data-pack registry. An inline instrument has these fields:

| Field | Saved form | Range | Absent | Wire form |
|-------|------------|-------|--------|-----------|
| `sound_event` | a sound event (STK-SHP-029) | STK-SHP-029 | necessary | STK-SHP-029 |
| `use_duration` | float | `+0.0` to `3.4028235E38` | necessary | 4 bytes |
| `range` | float | larger than `+0.0`, up to `3.4028235E38` | necessary | 4 bytes |
| `durability_damage` | int | `0..2147483647` | 0 | VarInt |
| `description` | text (STK-SHP-004) | each text | necessary | one network NBT |

The ranges of `use_duration` and `range` use a total order of floats. In that order, `-0.0` is
smaller than `+0.0`, and a NaN is larger than each other float. Thus `-0.0` is an error for
`use_duration`, and `+0.0` is an error for `range`. A NaN and an infinity are errors. The smallest
positive float is valid for `range`. `use_duration` is in seconds, and `range` is in blocks.
Another document states how a holder uses an instrument.

For example, the reference `minecraft:ponder_goat_horn` (id 4) has the wire form `05`. The inline
instrument `{"sound_event":"minecraft:entity.item.break","use_duration":7.0,"range":256.0,
"description":"Horn"}` has the wire form `00 8E05 40E00000 43800000 00 08 0004 486F726E`. Limits:
those of STK-SHP-004 only. Equality: as STK-SHP-033. Floats are equal as STK-EQ-005 states.
Prototypes: 1 prototype has this component with the reference `minecraft:ponder_goat_horn`.

### 8.5 Shapes of the container, bee, firework and banner types

This section states the shape of 8 more component types. STK-SHP-001 to STK-SHP-005 apply to each
rule of this section. STK-SHP-032 to STK-SHP-034 and STK-SHP-047 to STK-SHP-050 state the forms
that more than one rule uses. The fixture `item_nested` has the cases `charged_*`, `bundle_*` and
`container_*`. The fixture `item_records` has the cases `explosion_*`, `fireworks_*` and `loot_*`.
The fixture `item_holders` has the cases `banner_patterns_*`. The fixture `item_registry_refs` has
samples of `minecraft:bees`. The fixture `item_plain` has the cases of experiment E29. Each case
has the JSON, the NBT, the wire form and the hash that the game wrote.

**STK-SHP-047** (`source_suggested_black_box_confirmed`, wire). The rules of this section use this
form in addition to the forms of STK-SHP-002 and STK-SHP-032:

| Form | Saved form in NBT | Saved form in JSON | Hash node | Wire form |
|------|-------------------|--------------------|-----------|-----------|
| long | Long tag | number | long | a Long tag in the network NBT of the component (STK-SHP-055) |

A long is a signed 64-bit integer. The reader of the saved form converts a number to a long as
STK-SHP-002 states for an int, with 64 bits in place of 32 bits. In JSON, an integer from 2^63 to
2^64 − 1 gives the low 64 bits of the number. Thus `18446744073709551615` gives -1. A number with a
fraction loses its fraction. Thus `1.9` gives 1.

The value of the number applies, not its spelling. Thus `1e19`, `1.0e19` and
`10000000000000000000` each give -8446744073709551616, and `-1e19` gives 8446744073709551616.
Experiment E46 confirms these statements. Deviation D13 applies to a number with a fraction or an
exponent and more than 15 significant digits.

An integer larger than 2^64 − 1 gives 9223372036854775807. An integer smaller than -2^63 gives
-9223372036854775808. Thus `18446744073709551617` gives 9223372036854775807. A number whose
absolute value is too large for a double is an error, for example `1e400`. Deviation D13 records
the reference behaviour. The provenance of this paragraph is `design`. The conversion
of a Float tag or a Double tag has the provenance `source_suggested`.

**STK-SHP-048** (`source_suggested_black_box_confirmed`, wire). A dye colour is a name of a list
(STK-SHP-003). The list has these names and ids:

| Name | Id | Name | Id | Name | Id | Name | Id |
|------|----|------|----|------|----|------|----|
| `white` | 0 | `yellow` | 4 | `light_gray` | 8 | `brown` | 12 |
| `orange` | 1 | `lime` | 5 | `cyan` | 9 | `green` | 13 |
| `magenta` | 2 | `pink` | 6 | `purple` | 10 | `red` | 14 |
| `light_blue` | 3 | `gray` | 7 | `blue` | 11 | `black` | 15 |

The comparison of a name is exact. Thus `Red` is an error. The wire form is the id as a VarInt.
STK-SHP-005 states the reader of an id out of `0..15`.

**STK-SHP-049** (`source_suggested_black_box_confirmed`, wire). Entity data is an entity type and a
compound of free NBT. The entity type is an entry of the static registry `minecraft:entity_type`.
`assets/mcrs/reports/registries.json` gives the numeric ids. Each entity type is valid. For
example, `minecraft:bees` accepts the entity type `minecraft:pig`.

The saved form is one NBT compound, with the forms and the JSON conversions of STK-SHP-043. The
compound must have the key `id`. Its value is a String tag: the identifier of the entity type. The
reader takes the entity type from `id`, and keeps the other keys as the compound. The reader of the
saved form gives an error in these cases:

- the compound has no key `id`;
- the value of `id` is not a String tag;
- the value of `id` does not name an entity type.

The writer of the saved form writes the compound with the key `id` added, as an identifier with its
namespace. The hash node is the map node of that compound, as STK-SHP-043 states.

The wire form has these fields, in this order:

| Field | Wire form |
|-------|-----------|
| entity type | VarInt: the numeric id |
| compound | one network NBT of the compound, without the key `id` |

The network NBT has the limits of STK-SHP-004. An NBT that is not a compound is a decode error. The
end tag `00` in place of the compound is also a decode error. When the compound on the wire has the
key `id`, the reader drops that key. The entity type comes only from the VarInt. A numeric id that
names no entity type is a decode error (STK-SHP-077, deviation D18).

Equality: two values are equal when the entity types are equal and the compounds without `id` are
equal (STK-EQ-006).

**STK-SHP-050** (`source_suggested_black_box_confirmed`, wire). An element of the types
`minecraft:bundle_contents`, `minecraft:charged_projectiles` and `minecraft:container` holds one
item template (section 6.6). These statements apply to such an element:

- The saved form is the saved form of the item template (STK-TPL-002). The reader also accepts the
  string form. The writer always writes the map, and omits `count` when the count is 1.
- The wire form is the wire form of the item template (STK-TPL-003). It has no length prefix, also
  inside the wire stack with length prefix (STK-NET-011).
- No element holds the empty stack. In the saved form, the item air and a count out of `1..99` are
  errors (STK-TPL-002). In the wire form, the item air and the count 0 are decode errors with the
  text `Item must be non-empty` (STK-TPL-008).
- The patch of the item template keeps each patch entry, also an entry without effect
  (STK-TPL-007). The writers write each such entry. For example, an arrow with
  `minecraft:max_stack_size` 64 keeps that entry in the JSON, the NBT, the wire form and the hash.
- The rules of this section put no limit on the number of levels of nested item templates.
  STK-TPL-010 limits the NBT depth of the stack that holds them.

The hash of the component is the hash of its whole saved form (STK-HSH-004). The tree of an element
is the map of STK-TPL-002. The key `components` holds a map. Its keys are `<type>` and `!<type>`
with the namespace, as STK-SAV-003 states. The value of a `<type>` key is the saved form of the
nested component, as a subtree of the same tree. The value of a `!<type>` key is the empty map. The
hash does not use a separate hash of a nested component.

Equality: two elements are equal when their items, their counts and their patches are equal. Two
patches are equal when they have patch entries for the same component types, of the same kind, with
equal components (STK-PAT-007). A patch entry without effect takes part. Thus
`{"id":"minecraft:arrow"}` and `{"id":"minecraft:arrow","components":{"minecraft:max_stack_size":64}}`
are not equal.

**STK-SHP-051** (`source_suggested_black_box_confirmed`, wire). `minecraft:bundle_contents`:

| Field | Saved form | Range | Absent | Wire form |
|-------|------------|-------|--------|-----------|
| `(value)` | list of item template (STK-SHP-050) | no limit on the length | necessary | list of item template |

The order of the list has a meaning. The writers keep the order. The value has no other field.
`bundle.md` states the weight of the contents and a write into its entries. The selected element
and the extra check of strict validation (STK-VAL-001) are in section "Unresolved".

For example, `["minecraft:arrow",{"id":"minecraft:arrow","count":1,"components":{"minecraft:max_stack_size":64}}]`
gives the saved form
`[{"id":"minecraft:arrow"},{"id":"minecraft:arrow","components":{"minecraft:max_stack_size":64}}]`.
Its wire form is `02 8808 01 00 00 8808 01 01 00 01 40`, and its hash is -128193339. Limits: none
on the number of elements. Equality: the two lists have equal elements (STK-SHP-050) in the same
order. Prototypes: 17 prototypes have this component with the empty list `[]`. The other 1669
prototypes do not have it.

**STK-SHP-052** (`source_suggested_black_box_confirmed`, wire). `minecraft:charged_projectiles`:

| Field | Saved form | Range | Absent | Wire form |
|-------|------------|-------|--------|-----------|
| `(value)` | list of item template (STK-SHP-050) | 0 to 1024 elements | necessary | list of item template, at most 1024 elements |

Limits: 1024 elements. A saved form with more elements is not a valid saved form. A wire form with
a number larger than 1024 is a decode error. No reader removes the elements past the limit. The
order of the list has a meaning, and the writers keep it.

For example, the value with one firework rocket that has
`{"flight_duration":3,"explosions":[{"shape":"creeper","colors":[255]}]}` as `minecraft:fireworks`
has the wire form `01 8A0B 01 01 00 47 03 01 03 01 000000FF 00 00 00`.
Equality: the two lists have equal elements (STK-SHP-050) in the same order. Prototypes: 1
prototype has this component with the empty list `[]`. The other 1685 prototypes do not have it.

**STK-SHP-053** (`source_suggested_black_box_confirmed`, wire). `minecraft:container` holds the
slots of a container item. The value is a list of `n` slots, from slot 0 to slot `n - 1`. Each slot
holds an item template or nothing. Slot `n - 1` holds an item template. The empty value has `n` = 0.
`n` is at most 256.

The saved form is a list of maps, with 0 to 256 elements. Each map has these fields:

| Field | Saved form | Range | Absent | Wire form |
|-------|------------|-------|--------|-----------|
| `slot` | int | `0..255` | necessary | none: the position in the list of the wire form |
| `item` | item template (STK-SHP-050) | STK-SHP-050 | necessary | none: see below |

The reader of the saved form puts the item template of each map into its slot. When two maps have
one slot, the map that is later in the list wins. This is not an error. The limit of 256 counts
each map of the input, also a map with a repeated slot. The writer of the saved form writes one map
for each slot that holds an item template, in the order of the slot numbers. It writes no map for a
slot that holds nothing. Thus `[{"slot":5,"item":"minecraft:stone"},{"slot":2,"item":{"id":"minecraft:apple","count":3}}]`
gives `[{"slot":2,"item":{"id":"minecraft:apple","count":3}},{"slot":5,"item":{"id":"minecraft:stone"}}]`.

The wire form is a list of 0 to 256 elements. Element `i` is slot `i`. Each element is an optional
item template (STK-TPL-005): `00` for a slot that holds nothing, or `01` and the item template. The
writer writes `n` elements. A number larger than 256 is a decode error. For example, the value
above has the wire form `06 00 00 01 8608 03 00 00 00 00 01 01 01 00 00`. A value with one item
template in slot 255 has 256 elements on the wire.

The hash is the hash of the saved form (STK-SHP-050). Limits: 256 slots, and 256 maps in the saved
form. Equality: the two values have the same `n`, and each slot holds equal item templates or
nothing in both. The order of the maps in the input has no effect. Prototypes: 45 prototypes have
this component with the empty list `[]`. The other 1641 prototypes do not have it. A document for
containers states how a block copies the slots.

**STK-SHP-054** (`design`, wire). The reader of the wire form of `minecraft:container` drops each
element `00` at the end of the list. Thus `02 01 8808 01 00 00 00` gives the value with one slot,
and `01 00` gives the empty value. A writer must not write an element `00` at the end of the list.
Reason: a value must have one saved form, one wire form and one hash. The saved form has no form
for an empty slot at the end. Deviation D9 records the reference behaviour.

**STK-SHP-055** (`source_suggested_black_box_confirmed`, wire). `minecraft:container_loot`:

| Field | Saved form | Range | Absent | Wire form |
|-------|------------|-------|--------|-----------|
| `loot_table` | identifier | each identifier | necessary | in the network NBT |
| `seed` | long (STK-SHP-047) | each long | `0` | in the network NBT |

The wire form is the saved form as one network NBT (STK-TYP-003), with the limits of STK-SHP-004.
`loot_table` names an entry of the registry `minecraft:loot_table`. No reader checks that the loot
table exists. Thus `minecraft:chests/x` is valid. A string that is not an identifier is an error.

For example, `{"loot_table":"minecraft:chests/x","seed":-1}` has the hash -148875692. The wire
form of `{"loot_table":"minecraft:chests/simple_dungeon"}` is
`0A 08 000A 6C6F6F745F7461626C65 001F <the identifier> 00`. Limits: none. Equality: each field is
equal. Prototypes: no prototype has this component.

**STK-SHP-056** (`source_suggested_black_box_confirmed`, wire). `minecraft:bees` is a list of
occupants:

| Field | Saved form | Range | Absent | Wire form |
|-------|------------|-------|--------|-----------|
| `(value)` | list of occupant (below) | no limit on the length | necessary | list of occupant |

An occupant has these fields:

| Field | Saved form | Range | Absent | Wire form |
|-------|------------|-------|--------|-----------|
| `entity_data` | entity data (STK-SHP-049) | STK-SHP-049 | necessary | STK-SHP-049 |
| `ticks_in_hive` | int | each int | necessary | VarInt |
| `min_ticks_in_hive` | int | each int | necessary | VarInt |

The component puts no limit on the number of occupants. A list of 4 occupants is valid. A document
for hives states how many occupants a hive takes. A negative number of ticks is valid.

For example, `[{"entity_data":"{id:\"bee\",HasNectar:1b}","ticks_in_hive":-1,"min_ticks_in_hive":2400}]`
gives the saved form
`[{"entity_data":{"HasNectar":1,"id":"minecraft:bee"},"ticks_in_hive":-1,"min_ticks_in_hive":2400}]`
in JSON. In NBT, `HasNectar` stays a Byte tag. The wire form is
`01 0B 0A 01 0009 4861734E6563746172 01 00 FFFFFFFF0F E012`, and the hash is -1122153002. Limits:
none on the number of occupants. Equality: the two lists have equal occupants in the same order.
Two occupants are equal when each field is equal. Prototypes: 2 prototypes have this component with
the empty list `[]`. The other 1684 prototypes do not have it.

**STK-SHP-057** (`source_suggested_black_box_confirmed`, wire). `minecraft:firework_explosion`:

| Field | Saved form | Range | Absent | Wire form |
|-------|------------|-------|--------|-----------|
| `shape` | name of the list "firework shape" (below) | below | necessary | VarInt: the id |
| `colors` | list of integer colour (STK-SHP-032) | each int | the empty list | list of 4 bytes |
| `fade_colors` | list of integer colour (STK-SHP-032) | each int | the empty list | list of 4 bytes |
| `has_trail` | boolean | `false`, `true` | `false` | one byte |
| `has_twinkle` | boolean | `false`, `true` | `false` | one byte |

The list "firework shape" has the names `small_ball` 0, `large_ball` 1, `star` 2, `creeper` 3 and
`burst` 4. The comparison of a name is exact. Thus `STAR` is an error. An element of `colors` or
`fade_colors` is an integer colour of STK-SHP-032, so a list of 3 numbers is an error. In
NBT, each list is a List tag of Int tags.

For example, `{"shape":"star","colors":[16711680,65280],"fade_colors":[255],"has_trail":true,"has_twinkle":true}`
has the wire form `02 02 00FF0000 0000FF00 01 000000FF 01 01`. The value `{"shape":"small_ball"}`
has the wire form `00 00 00 00 00`. Limits: none on the number of colours. Equality: each field is
equal. The order of each list has an effect. Prototypes: no prototype has this component.

**STK-SHP-058** (`source_suggested_black_box_confirmed`, wire). `minecraft:fireworks`:

| Field | Saved form | Range | Absent | Wire form |
|-------|------------|-------|--------|-----------|
| `flight_duration` | unsigned byte (STK-SHP-034) | each int | `0` | VarInt, `0..255` |
| `explosions` | list of firework explosion (STK-SHP-057) | 0 to 256 elements | the empty list | list of firework explosion, at most 256 elements |

`flight_duration` has the saved form, the reader and the hash node of the unsigned byte of
STK-SHP-034. Thus `255` gives `-1` in JSON, `-1b` in NBT and `FF01` on the wire. `300` gives 44,
and `-1` gives 255. The wire form is a VarInt with the number in `0..255`, not one byte.

The reference reader of the wire form keeps each VarInt as the flight duration. Such a value out of
`0..255` has no saved form. The reader of this project gives a decode error for a number out of
`0..255`. The provenance of this paragraph is `design`. Deviation D10 records the reference
behaviour.

Limits: 256 explosions. A saved form with more explosions is not a valid saved form. A wire form
with a number larger than 256 is a decode error. For example,
`{"flight_duration":-56,"explosions":[{"shape":"burst","colors":[1]}]}` has the wire form
`C801 01 04 01 00000001 00 00 00`. Equality: each field is equal, and the two lists have equal
explosions in the same order. Prototypes: 1 prototype has this component with
`{"flight_duration":1}`. The other 1685 prototypes do not have it.

**STK-SHP-059** (`source_suggested_black_box_confirmed`, wire). `minecraft:banner_patterns` is a
list of layers:

| Field | Saved form | Range | Absent | Wire form |
|-------|------------|-------|--------|-----------|
| `(value)` | list of layer (below) | no limit on the length | necessary | list of layer |

A layer has these fields:

| Field | Saved form | Range | Absent | Wire form |
|-------|------------|-------|--------|-----------|
| `pattern` | referenced value of the registry `minecraft:banner_pattern` (STK-SHP-033) | STK-SHP-033 | necessary | STK-SHP-033 |
| `color` | dye colour (STK-SHP-048) | STK-SHP-048 | necessary | VarInt: the id |

`minecraft:banner_pattern` is a data-pack registry. An inline banner pattern has these fields:

| Field | Saved form | Range | Absent | Wire form |
|-------|------------|-------|--------|-----------|
| `asset_id` | identifier | each identifier | necessary | String (32767) |
| `translation_key` | string | each string | necessary | String (32767) |

`asset_id` names an asset of a resource pack. No reader checks that the asset exists, or that a
translation of `translation_key` exists. The component puts no limit on the number of layers. A
list of 7 layers is valid. A document for the loom states the limit of a loom.

The order of the layers has a meaning, and the writers keep it. For example,
`[{"pattern":"minecraft:creeper","color":"red"},{"pattern":{"asset_id":"mcrs:x","translation_key":"block.mcrs.banner.x"},"color":"light_blue"}]`
has the wire form `02 05 0E 00 06 6D6372733A78 13 <the translation key> 03`. The reference
`minecraft:creeper` has the id 4. Limits: those of the strings only. Equality: the two lists have
equal layers in the same order. Two layers are equal when each field is equal (STK-SHP-033).
Prototypes: 17 prototypes have this component with the empty list `[]`. The other 1669 prototypes
do not have it.

### 8.6 Shapes of the stored enchantment and painting variant types

This section states the shape of 2 more component types. STK-SHP-001 to STK-SHP-005 apply to each
rule of this section. The fixture `item_plain` has the cases of experiment E30. Each case has the
JSON, the NBT, the wire form and the hash that the game wrote. The fixture `item_registry_refs` has
one sample of `minecraft:stored_enchantments`.

**STK-SHP-060** (`source_suggested_black_box_confirmed`, wire). `minecraft:stored_enchantments` has
the shape of `minecraft:enchantments` (STK-SHP-015). The saved form, the ranges, the wire form, the
hash node and the equality are the same. Deviation D5 also applies to this component type. Only the
type id is different: 13 for `minecraft:enchantments` and 46 for `minecraft:stored_enchantments`.

The component holds the enchantments that an enchanted book stores. They do not act on the holder of
the stack. Another document states how an anvil applies them to another stack.

For example, `{"sharpness":255}` gives the saved form `{"minecraft:sharpness":255}`, the wire form
`01 21 FF01` and the hash -604126434. The empty map `{}` has the wire form `00` and the hash
-982207288. The wire form `02 21 01 21 02` gives `{"minecraft:sharpness":2}`. The wire form
`01 FF01 01` names no enchantment, thus it is a decode error.

Prototypes: 1 prototype has this component. It is `minecraft:enchanted_book`, with the empty map
`{}`. The other 1685 prototypes do not have it.

**STK-SHP-061** (`source_suggested_black_box_confirmed`, wire). `minecraft:painting/variant`:

| Field | Saved form | Range | Absent | Wire form |
|-------|------------|-------|--------|-----------|
| `(value)` | entry of the registry `minecraft:painting_variant` | each entry | necessary | VarInt: the numeric id of the entry plus 1 |

`minecraft:painting_variant` is a data-pack registry. The numeric id is the id that the server sent
for this connection (`registry.md`). The component sets the variant of the painting that the item
places. Another document states the painting.

The saved form is one String tag: the identifier of the entry. The reader accepts an identifier
without a namespace. The saved form has no inline painting variant. Thus a map is an error, also a
map with the fields of a painting variant. A number is an error. An identifier that names no entry
is an error. The hash node is a string node with the namespace.

The wire form is the wire form of a reference of STK-SHP-033: the numeric id plus 1. STK-SHP-062
states the VarInt 0. For example, `"minecraft:kebab"` has the numeric id 24 in the vanilla
registry. It has the wire form `19` and the hash -670067346. `"aztec"` gives `"minecraft:aztec"`,
the wire form `02` and the hash -260769345. The wire form `01` gives `minecraft:alban`, the entry
with the numeric id 0. The wire form `FF01` names no entry, thus it is a decode error.

Limits: none. Equality: the two values name the same entry. Prototypes: no prototype has this
component.

**STK-SHP-062** (`design`, deviation). The reader of the wire form of `minecraft:painting/variant`
gives a decode error for the VarInt 0. A writer must not write the VarInt 0. In the reference, the
VarInt 0 starts an inline painting variant, and such a value has no saved form (STK-SHP-061).
Reason: a reader must not accept a value that the writer of the saved form and the hash cannot
write. Deviation D14 records the reference behaviour.

### 8.7 Shape of the attack range type

This section states the shape of 1 more component type. STK-SHP-001 to STK-SHP-005 apply to the
rule of this section.

**STK-SHP-064** (`source_suggested`, wire). `minecraft:attack_range`:

| Field | Saved form | Range | Absent | Wire form |
|-------|------------|-------|--------|-----------|
| `min_reach` | float | `+0.0` to `64.0` | `0.0` | 4 bytes |
| `max_reach` | float | `+0.0` to `64.0` | `3.0` | 4 bytes |
| `min_creative_reach` | float | `+0.0` to `64.0` | `0.0` | 4 bytes |
| `max_creative_reach` | float | `+0.0` to `64.0` | `5.0` | 4 bytes |
| `hitbox_margin` | float | `+0.0` to `1.0` | `0.3` | 4 bytes |
| `mob_factor` | float | `+0.0` to `2.0` | `1.0` | 4 bytes |

The ranges use the total order of floats of STK-SHP-046. Thus `-0.0`, a NaN and an infinity are
errors for each field. The wire form is the six floats in the order of the rows, 24 bytes in total.
It has no count and no presence byte. The reader of the wire form does not check the ranges. The
reader does not check that a minimum is at most its maximum. `reach.md`, RCH-RNG-002 to
RCH-RNG-004, states how a holder uses the values.

For example, the saved form `{}` gives the defaults, with the wire form
`00000000 40400000 00000000 40A00000 3E99999A 3F800000`. The value of the spears below has the wire
form `40000000 40900000 40000000 40D00000 3E000000 3F000000`.

Limits: none. Equality: the two values have equal fields. Floats are equal as STK-EQ-005 states.
Prototypes: 7 prototypes have this component. They are the spears `minecraft:wooden_spear`,
`minecraft:stone_spear`, `minecraft:copper_spear`, `minecraft:iron_spear`,
`minecraft:golden_spear`, `minecraft:diamond_spear` and `minecraft:netherite_spear`. Each has the
value `{"min_reach":2.0,"max_reach":4.5,"min_creative_reach":2.0,"max_creative_reach":6.5,
"hitbox_margin":0.125,"mob_factor":0.5}`. The other 1679 prototypes do not have it.

### 8.8 The shape file, the block predicate, the predicate types and the jukebox song

This section states the shape of 3 more component types: `minecraft:can_place_on`,
`minecraft:can_break` and `minecraft:jukebox_playable`. It also states the forms that the shape file
needs in addition to the rules of sections 8.1 to 8.7. STK-SHP-001 to STK-SHP-005 apply to each rule
of this section. Experiment E32 gives the samples of this section.

**STK-SHP-065** (`source_suggested_black_box_confirmed`, wire). The fixture
`docs/spec/fixtures/item-component-shapes.json` is the shape file. It states as data the shape of
each of the 123 component types, each of the 15 predicate types and each of the 8 standalone roots.
The rules of section 8 and of `predicates.md`, section 3.3, state the same shapes in text. When the
file and a rule differ, the rule applies, and the difference is a defect of the file.

The section `roots` of the file has the standalone roots. A reader of one of these values reads it
with the shape of its root, in the saved form:

| Root | Value | Shape | Rules |
|------|-------|-------|-------|
| `item_predicate` | one item predicate | the node `item_predicate` | REG-FLD-613, PRED-ITM-001 |
| `block_predicate` | one block predicate | the node `data_pack_block_predicate`: the fields of the node `block_predicate`, with no `max` | REG-FLD-614, PRED-BLK-002 |
| `mob_effects_predicate` | one mob effects predicate | the node `mob_effects_predicate` | REG-FLD-622 |
| `entity_predicates` | the field `predicates` of an entity predicate | the keyed map of `predicates` of an item predicate, with no `max` | REG-FLD-638, PRED-ENT-021 |
| `entity_components` | the field `components` of an entity predicate | the keyed map of `components` of an item predicate | REG-FLD-637, PRED-ENT-021 |
| `book_title` | the field `title` of the item modifier `set_book_cover` | the node `filterable_string_32`, which is also the shape of `title` of `minecraft:written_book_content` | REG-FLD-784 |
| `writable_book_page` | one element of `pages` of the item modifier `set_writable_book_pages` | the node `filterable_string_1024`, which is also the shape of a page of `minecraft:writable_book_content` | REG-FLD-786 |
| `written_book_page` | one element of `pages` of the item modifier `set_written_book_pages` | the node `filterable_text`, which is also the shape of a page of `minecraft:written_book_content` | REG-FLD-785 |

These statements apply to each standalone root:

- STK-SHP-001 and STK-SHP-002 apply to the shape of the root. Thus the reader ignores a key that a
  record of the shape does not list (REG-FLD-006). A key of a keyed map that names nothing is an
  error (REG-FLD-006, STK-SHP-077).
- A root has no default. The document of the place of the value states if the value is optional.
- The root `block_predicate` is one map. The reader refuses a list, also a list with one element.
  Only `minecraft:can_place_on` and `minecraft:can_break` accept a list (STK-SHP-067). Thus the
  loot condition `match_block` and the field `block` of a location predicate take one map.
  Experiment E43 confirms this statement.
- A root has no wire form of its own. A value of a root is in a wire form only inside a component
  or inside the value of a predicate type, and that rule states the wire form.
- STK-SHP-078 states the limits of the roots.

The fixture `docs/spec/fixtures/item-component-samples.json` holds at least one sample of each
component type and each predicate type. A sample has the input, the saved form in JSON and in NBT,
the hash and the wire form that the game wrote. A sample of a type that is not a saved type has
only its value and its wire form. Its value is in the JSON notation of the shape, for example
`"scale"` for `minecraft:map_post_processing`. Only its wire form comes from the game.

A sample with the key `saved_source` and the value `nbt` holds free NBT (STK-SHP-043) at its root.
Its field `json` does not keep the tag kinds. Thus a comparison that starts from the saved form of
such a sample must read its field `nbt`. A read of its field `json` gives a different value.

The wire forms of the samples use the numeric ids of a server that has only the vanilla data pack.
For each data-pack registry that a sample uses, the numeric id of an entry is its index in the list
of entries of that registry in `assets/mcrs/reports/names.json`. Experiment E36 confirms this for
22 registries.

The key `default` of a field gives the default of that field. The default is a constant, or the
value of another field of the same map, as `{"field": "messages"}`. A field with a default obeys
these statements in each format:

- The reader takes the default when the field is absent.
- The writer of the saved form omits the field when its value is equal to the default.
- The writer of the wire form writes the Boolean `00` for a field of the shape `optional` when its
  value is equal to the default. The wire form of each other field has no absent form. Thus the
  writer always writes such a field (STK-SHP-001).
- A form without the field and a form with the field equal to the default give equal values.

The key `write` with the value `always` is the one exception. The writer of the saved form then
writes the field also when its value is equal to the default. For example, `show_icon`
(STK-SHP-034) and `decal` of `minecraft:trim` have `write: always`. For each field with a default,
at least one sample holds the field at its default. Experiment E37 gives the samples that the
other experiments do not give.

A sample with the key `wire_source` and the value `read` holds in its field `wire` a wire form that
the game read. Its fields `input`, `json`, `nbt` and `hash` hold the saved form and the hash of
the value that the reader gave. Such a sample has one of these differences:

- A write of the value to the wire form gives different bytes, as for the amplifier `300`.
- A read of the saved form gives a different value, as for a patch entry of a type that is not a
  saved type (STK-SAV-009).

Thus a comparison of such a sample must start from its field `wire`. A sample of a value that has no
hash (STK-HSH-008) has no field `hash`. Experiment E38 gives these samples.

The key `saved` with the value `none` beside the kind of a component type states that the type is
not a saved type (STK-TYP-002). The writer of the saved form of a stack omits a patch entry of such
a type (STK-SAV-009). The key `swap_animation` with the value `ignore` beside the kind of a
component type states that the type has the flag "ignore swap animation" of the game. Only
`minecraft:damage` has this flag. The fixture
`crates/data/protocol/mcrs_minecraft_protocol_game/tests/fixtures/item/kinds.json` gives the flag
of each component type. The tool `tools/vanilla-oracle` recorded that fixture from the game. The
shape `{"unit": {}}` is the same shape as `"unit"`. The shape
`"byte"` is the unsigned byte of STK-SHP-034. Its reader of the wire form gives a decode error for a
number out of `0..255`, as for `flight_duration` (STK-SHP-058). The shape
`{"byte": {"wire": "clamp"}}` is the same unsigned byte, but its reader of the wire form changes such
a number to the nearest limit, as for the amplifier (STK-SHP-034). Two samples of
`minecraft:potion_contents` hold the amplifier `300` and `-1` on the wire (experiment E38). The key
`wire` with the value `checked` in an `int` shape states a check of the range on the wire
(STK-SHP-080).

The shape `nbt` holds free NBT (STK-SHP-043). The key `saved` of the shape states the saved form of
the compound. The wire form is one network NBT of the compound, for each value of the key.

- `compound`: the writer writes the compound. The reader also accepts a string of SNBT that gives a
  compound. `minecraft:custom_data` and `minecraft:bucket_entity_data` have this value.
- `snbt`: the writer writes the SNBT string of the compound. The reader also accepts the compound.
  The predicate type `minecraft:custom_data` and the field `nbt` of a block predicate have this
  value.

For each value, a string that does not give a compound is an error.

Some component types have no table in section 8, for example `minecraft:consumable` and
`minecraft:pot_decorations`. For such a type, the file is the statement of the shape.
STK-SHP-001 and STK-SHP-002 apply to each record of the file, as to a table. Thus the reader of the
saved form ignores the key `extra` in `{"back":"minecraft:brick","extra":1}` of
`minecraft:pot_decorations` (experiment E46).

The key `read` with the value `lenient` beside the shape of a field changes the reader of the saved
form. A value of the field that is not valid for its shape gives an absent field. The reader then
takes the default of the field, or keeps no value when the field has no default. The map stays
valid. This is an exception to STK-SHP-001. The key does not change the writer or the wire form.
Three fields have this key:

- `range` of an inline sound event, with no default (STK-SHP-029);
- `duration` of an entry of `minecraft:suspicious_stew_effects`, with the default 160 (STK-SHP-044);
- `filtered_messages` of a sign text, with the value of `messages` as the default (STK-SHP-071).

The key applies to the full value of the field. When one element of a list is not valid, the full
list is not valid. `translation-nbt.md`, TRN-NBT-004, states what a translation hop does with such a
value.

The shape `tag_name` holds the identifier of a tag. Its saved form is a String with the prefix `#`
before the identifier.

A field can have an unstated default. The file gives no key `default` for such a field, and the
field is not `optional`. A release of STK-SHP-086 nevertheless takes a value for the absent field,
for example a sound or an empty map. The fixture of STK-SHP-086 states that value. The writer of the
saved form always writes such a field.

The key `bare` of a `record` names one field. The value of that field can stand in place of the
map. A release can also have a bare element: one element of that field, which is a list, stands in
place of the map. The list `bare` of the fixture of STK-SHP-086 states each release and each bare
element.

**STK-SHP-066** (`source_suggested_black_box_confirmed`, wire). Some values have two cases, and a
boolean byte selects the case on the wire. The saved form has no tag for the case. The reader of
the saved form tries the cases in a fixed order and takes the first case that accepts the value.

| Value | Case for `01` | Case for `00` | First case of the saved reader |
|-------|---------------|---------------|--------------------------------|
| `minecraft:profile` (STK-SHP-023) | full profile | partial profile | full profile |
| the value of a state property in a block predicate (STK-SHP-067) | an exact value | a range | an exact value |
| `layers` of `minecraft:compostable`, `burn_time` of `minecraft:cooking_fuel`, `uses` of `minecraft:brewing_fuel` | an int of 4 bytes | the identifier of a context int provider | the int |
| `speed_multiplier` of `minecraft:cooking_fuel` and of `minecraft:brewing_fuel` | a float | the identifier of a context float provider | the float |

After the boolean byte, the wire form has the case in its own wire form. For example,
`{"burn_time":200,"speed_multiplier":"minecraft:cooking/speed_default"}` of
`minecraft:cooking_fuel` has the wire form `01 000000C8 00 1F <the identifier>`.

**STK-SHP-067** (`source_suggested_black_box_confirmed`, wire). `minecraft:can_place_on` and
`minecraft:can_break` have the same shape:

| Field | Saved form | Range | Absent | Wire form |
|-------|------------|-------|--------|-----------|
| `(value)` | list of block predicate (below); one block predicate when the list has 1 element | 1 or more elements | necessary | list of block predicate |

The reader of the saved form accepts a list and one block predicate. The writer writes one block
predicate when the list has 1 element, and a list for each other number. The empty list is an
error. The wire form has no limit on the number of block predicates. A wire form with 0 block
predicates has no valid saved form, so STK-NET-009 applies.

`registry-fields.md`, REG-FLD-614, states the saved form of a block predicate. Its wire form has
these parts, in this order:

| Part | Wire form |
|------|-----------|
| `blocks` | Boolean; when `01`, a block set in the form of STK-SHP-030 with the registry `minecraft:block` |
| `state` | Boolean; when `01`, VarInt: the number of properties, then each property: its name as String (32767), then its value (below) |
| `nbt` | Boolean; when `01`, one network NBT of the compound |
| `components` | VarInt: the number of entries, then each entry: the type id as VarInt, then the component in the wire form of its type |
| `predicates` | VarInt: the number of entries, at most 64, then each entry as below |

The value of a state property has the boolean case of STK-SHP-066. `01` is followed by the exact
value as String (32767). `00` is followed by `min` and `max`. Each of the two is a Boolean, then a
String (32767) when the Boolean is `01`.

An entry of `predicates` has these parts:

1. A Boolean: `01` when the key is a predicate type, `00` when the key is only a component type.
2. VarInt: the numeric id of the key in the registry `minecraft:data_component_predicate_type` or
   `minecraft:data_component_type`.
3. One network NBT: the saved form of the value of the entry.

A key that is both a predicate type and a component type is a predicate type, as REG-FLD-597
states. The value of a key that is only a component type is the empty map. Its wire form is
`0A 00`. A number of entries larger than 64 is a decode error. The order of the entries of
`components` and of `predicates` has no meaning. A reader must accept each order.

For example, `{"blocks":"minecraft:oak_log","state":{"axis":"y"}}` has the saved form of one block
predicate. Its wire form is `01 01 02 33 01 01 04 61786973 01 01 79 00 00 00`, and its hash is
-300573918. An entry of `predicates` with the key `minecraft:custom_name` has the wire form
`00 06 0A 00`. An entry with the key `minecraft:custom_data` and the value `"{x:1}"` has the wire
form `01 04 08 0005 7B783A317D`.

Limits: 64 entries of `predicates` in each format (STK-SHP-073). Equality: the two lists have equal block
predicates in the same order. Prototypes: no prototype has either component.

**STK-SHP-068** (`source_suggested_black_box_confirmed`, wire). The value of a predicate type has the
shape that `predicates.md`, PRED-ITM-010 to PRED-ITM-023, and REG-FLD-598 to REG-FLD-615 state.
Thus the saved form of a value that holds a predicate is not free NBT. The writer of the saved
form writes each value in the form of its shape, and the hash comes from that saved form
(STK-HSH-004).

Number bounds (REG-FLD-646) occur in many predicates. The writer writes one bare number when `min`
is equal to `max`. When a field of bounds has the default "any", the writer omits the field for
the bounds with no limit. The field `size` of a collection predicate is optional and has no
default, so the writer writes `{}` for bounds with no limit there. For example,
`{"count":{"min":5,"max":5}}` of `minecraft:lock` gives the saved form `{"count":5}`. The bounds
`{"min":2,"max":10}` stay a map.

**STK-SHP-069** (`source_suggested_black_box_confirmed`, wire). `minecraft:jukebox_playable`:

| Field | Saved form | Range | Absent | Wire form |
|-------|------------|-------|--------|-----------|
| `(value)` | entry of the registry `minecraft:jukebox_song` | each entry | necessary | a referenced value of STK-SHP-033 |

`minecraft:jukebox_song` is a data-pack registry. The saved form is one String tag: the identifier
of the entry. The reader accepts an identifier without a namespace. The saved form has no inline
song. Thus a map is an error, also a map with the fields of a jukebox song. The hash node is a
string node with the namespace.

The wire form is the wire form of a referenced value of STK-SHP-033. A reference is the numeric id
plus 1. The VarInt 0 starts an inline song. An inline song has these fields, in this order:

| Field | Wire form |
|-------|-----------|
| `sound_event` | a sound event (STK-SHP-029) |
| `description` | a text (STK-SHP-004) |
| `length_in_seconds` | 4 bytes, a float |
| `comparator_output` | VarInt |

An inline song has no saved form, so STK-NET-009 applies to a stack with such a value. A writer
must not write an inline song. Experiment E34 shows that the reference reader of the wire form reads
an inline song, and that the reader of the saved form refuses a map. For example,
`"minecraft:pigstep"` has the wire form `10` and the hash -1338710766. Limits: none. Equality: the two values name the same entry. Prototypes: 23
prototypes have this component, each with a reference. The other 1663 prototypes do not have it.

### 8.9 The order of map entries, the sign text and the book types

This section states the order of the entries of a map in the wire form. It also states the shape
of 4 more component types: `minecraft:sign_text_front`, `minecraft:sign_text_back`,
`minecraft:writable_book_content` and `minecraft:written_book_content`. STK-SHP-001 to STK-SHP-005
apply to each rule of this section. Experiment E35 gives the facts of this section.

**STK-SHP-070** (`source_suggested_black_box_confirmed`, unspecified). Two causes make an order in
the wire form free. Each cause is a property of a form, not of a component type.

The first cause is a map of the wire form. These values are maps in the wire form:

- `minecraft:enchantments` and `minecraft:stored_enchantments` (STK-SHP-015, STK-SHP-060);
- `minecraft:block_state` (STK-SHP-038);
- `state`, `components` and `predicates` of a block predicate (STK-SHP-067);
- the patch of a stack in a component value, for example in `minecraft:use_remainder`.

The order of the entries of such a map in the wire form is the choice of the writer. A reader must
accept each order. Two wire forms that differ only in this order give equal values. A parity test
that compares a wire form with a saved form, or two wire forms from two sources, must compare the
entries of such a map as a set.

The reference writes the entries in the order of the value. A read of the saved form in JSON keeps
the order of the keys of the JSON text. Thus the reference writes a JSON input with the order of
its keys, and a wire form from the saved form in JSON has the order of that JSON. This is not true
for the two enchantment types. Two runs of the game with one JSON input gave two different orders
of the enchantments. A read of the saved form in NBT gives an order that is not specified, because
an NBT compound has no order. This sentence has the provenance `source_suggested`.

The second cause is a compound in a network NBT. A compound has no order. This is true for each
value whose wire form holds a network NBT:

- a text (STK-SHP-004);
- a value of the shapes `nbt`, `saved_nbt` and `typed_nbt` of the shape file, for example
  `minecraft:lock` (STK-SHP-068), `minecraft:container_loot` and `minecraft:map_decorations`;
- the value of an entry of `predicates` of a block predicate (STK-SHP-067).

The order of the keys of each compound in such a network NBT is not specified. A reader must
accept each order. A parity test must compare the keys of each such compound as a set. For
`minecraft:lock`, two JSON inputs with the keys in two different orders gave the same wire form.

**STK-SHP-071** (`source_suggested_black_box_confirmed`, wire). `minecraft:sign_text_front` and
`minecraft:sign_text_back` have the same shape:

| Field | Saved form | Range | Absent | Wire form |
|-------|------------|-------|--------|-----------|
| `messages` | list of 4 texts (STK-SHP-004) | 4 elements | necessary | the 4 texts, with no number of elements |
| `filtered_messages` | list of 4 texts | 4 elements | the value of `messages` | Boolean; when `01`, the 4 texts |
| `color` | dye colour (STK-SHP-048) | STK-SHP-048 | `black` | VarInt: the id |
| `has_glowing_text` | boolean | `false`, `true` | `false` | one byte |

The value always holds the two lists of lines. When a form has no filtered lines, the filtered
lines of the value are equal to `messages`. This statement has the provenance `source_suggested`.

The default of `filtered_messages` is the value of `messages`, so the default rule of STK-SHP-065
applies. When the filtered lines are equal to `messages`, the writer of the saved form omits the
key `filtered_messages`. The writer of the wire form then writes the Boolean `00`. When the
filtered lines are different, each writer writes them. Experiment E35 shows it: the wire form with `01` and
4 lines equal to `messages` gives a saved form without `filtered_messages`. The writer of the saved
form always writes `messages`, because it is necessary. The shape file gives `color` and
`has_glowing_text` `write: always`, so the writer of the saved form always writes them too.

An invalid `filtered_messages` in the saved form is not an error for any reader. The value then has
filtered lines that are equal to `messages`. This applies also when only one of the 4 texts is not
valid. An invalid `color` and an invalid `has_glowing_text` are errors (STK-SHP-001). Only the
reader of a world file repairs these two fields (STK-SAV-006). Experiment E5 of
`block-entity-sync.md` shows these results for a command argument and for a sign stack in a chest.

For example, `{"messages":["a","b","",""]}` has the wire form
`08 0001 61 08 0001 62 08 0000 08 0000 00 0F 00`. Each line is a String tag of network NBT. Limits:
4 lines in each list. Equality: each field is equal. Thus the wire forms with `00` and with `01`
and lines equal to `messages` give equal values. Prototypes: 26 prototypes have each component
with `{"messages":["","","",""],"color":"black","has_glowing_text":false}`. The other 1660
prototypes do not have it.

**STK-SHP-072** (`source_suggested_black_box_confirmed`, wire). A filterable value has a raw value
and an optional filtered value:

| Field | Saved form | Range | Absent | Wire form |
|-------|------------|-------|--------|-----------|
| `raw` | the form of the value | the range of the value | necessary | the wire form of the value |
| `filtered` | the form of the value | the range of the value | no value | Boolean; when `01`, the wire form of the value |

The saved form is a map with these fields, or one bare value. The reader of the saved form tries
the map first. When that read fails, it reads the saved form as one bare value of `raw`. Thus the
text `{"text":"x","bold":true}` is a bare text, because the map has no key `raw`. The map
`{"filtered":"x"}` is an error for a filterable string. The writer of the saved form always writes
the map. Thus `"hello"` gives `{"raw":"hello"}`.

`minecraft:writable_book_content`:

| Field | Saved form | Range | Absent | Wire form |
|-------|------------|-------|--------|-----------|
| `pages` | list of filterable string; the string has at most 1024 code units | 0 to 100 elements | the empty list | list of filterable string |

`minecraft:written_book_content`:

| Field | Saved form | Range | Absent | Wire form |
|-------|------------|-------|--------|-----------|
| `title` | filterable string; the string has at most 32 code units | | necessary | filterable string |
| `author` | string | at most 32767 code units | necessary | String (32767) |
| `generation` | int | `0..3` | `0` | VarInt; a decode error out of `0..3` |
| `pages` | list of filterable text (STK-SHP-004) | no limit on the number; the page bound for each page | the empty list | list of filterable text |
| `resolved` | boolean | `false`, `true` | `false` | one byte |

The reader of the wire form gives a decode error for a `generation` out of `0..3` (STK-SHP-080).
Thus the VarInts 4 and -1 give a decode error, and 3 gives the generation 3.

Each page of `minecraft:written_book_content` has the page bound of `registry-fields.md`,
REG-FLD-561. The bound applies to `raw` and to `filtered`. It counts the UTF-16 code units of the
compact JSON text that the writer of the saved form writes for the page. Thus the count depends on
the value, not on the input. The maximum is 32767. The reader of the saved form refuses a larger
page, in NBT and in JSON.

The reader of the wire form does not check the page bound. The writer of the saved form does not
check it either. A stack with such a page has no valid saved form. Thus the check of
STK-NET-009 refuses the stack (deviation D21). A server must not send such a page (STK-SHP-005).

For example, a page of 32765 `a` is valid, and a page of 32766 `a` is an error. A page of 16382
`"` is valid, because each `"` counts as 2 code units. A page of 32765 `é` is valid, because the
bound counts code units, not bytes. The wire form of a page of 32766 `a` gives a value.
Experiment E46 confirms these cases.

For example, `{"pages":["hello","world"]}` of `minecraft:writable_book_content` has the wire form
`02 05 68656C6C6F 00 05 776F726C64 00`. Equality: each field is equal, and the lists have equal
elements in the same order. Prototypes: 1 prototype has `minecraft:writable_book_content` with
`{}`. No prototype has `minecraft:written_book_content`.

### 8.10 The limits of the shape file

This section states which reader applies each `max` of the shape file. Experiment E39 gives the
facts of this section.

**STK-SHP-073** (`source_suggested_black_box_confirmed`, wire). The shape file gives a `max` to
the shapes `list`, `multimap`, `keyed_map`, `slots` and `string`. For a string, the `max` is a
number of UTF-16 code units. For each other shape, the `max` is a number of elements, of entries
or of slots. A `max` is one of two kinds:

- A binary `max`: no node `nbt`, `saved_nbt` or `typed_nbt` is above the node of the `max`. Thus
  the wire form of the value holds its own count or its own string.
- A `max` in NBT: such a node is above the node of the `max`. Thus the wire form of the value is
  part of one network NBT.

These statements apply to each binary `max`:

1. The reader of the wire form gives a decode error for a number larger than the `max`. For a
   list, a multimap, a keyed map and slots, the decode error occurs at the VarInt of the number,
   before the first element.
2. A string has the wire form String (n) of `login.md`, section 0.2, where n is the `max`.
3. The reader of the saved form refuses a value with a number larger than the `max`, in NBT and in
   JSON. Thus such a value is not a valid saved form (STK-SAV-005).
4. A writer must not write a value with a number larger than the `max`.

For three binary `max` values, statement 3 is deviation D17: `author` of
`minecraft:written_book_content`, each string of `state` of a block predicate, and `predicates` of
a block predicate. Deviation D6 of STK-SHP-025 applies to the map form of the properties of a
profile.

The shape file gives no `max` in NBT. In a stack, an item predicate occurs only in `minecraft:lock`
and in the value of a predicate type, and the wire form of each is a network NBT. Thus no reader
limits the number of entries of `predicates` of an item predicate. A lock with 65 entries of
`predicates` is valid in each format. STK-SHP-078 states the limits of a value outside a stack. STK-SHP-074 and STK-SHP-075 state the limit of a string without a `max`.

The `max` 2147483647 of `pages` of `minecraft:written_book_content` is the largest number that a
VarInt holds. Thus it is no limit, as STK-SHP-072 states.

| Shape | Value and `max` | Reader of the wire form | Reader of the saved form |
|-------|-----------------|-------------------------|--------------------------|
| `list` | `minecraft:lore` 256; `minecraft:charged_projectiles` 1024; `pages` of `minecraft:writable_book_content` 100; `explosions` of `minecraft:fireworks` 256 | applies | applies |
| `list` | `pages` of `minecraft:written_book_content` 2147483647 | no limit | no limit |
| `slots` | `minecraft:container` 256 | applies | applies |
| `multimap` | the properties of a profile 16 | applies | applies (D6 for the map form) |
| `keyed_map` | `predicates` of a block predicate 64 | applies | applies (D17) |
| `string` | a player name 16; `name` 64, `value` 32767 and `signature` 1024 of a property; a page of `minecraft:writable_book_content` 1024; `title` of `minecraft:written_book_content` 32 | applies | applies (D6 for the map form of the properties) |
| `string` | `author` of `minecraft:written_book_content` 32767; each string of `state` of a block predicate 32767 | applies | applies (D17) |

**STK-SHP-074** (`source_suggested_black_box_confirmed`, wire). A string without a `max` in the
shape file has the limit of its wire form. When the wire form of the string is String (32767) of
`login.md`, section 0.2, the string has the `max` 32767. Statements 1 to 4 of STK-SHP-073 apply to
it, as to a binary `max`. Statement 3 is deviation D17. These strings are examples:

- the identifier of `minecraft:item_model`, `minecraft:tooltip_style` and
  `minecraft:note_block_sound`;
- each element of `strings` of `minecraft:custom_model_data`;
- `custom_name` of `minecraft:potion_contents`;
- each key and each value of `minecraft:block_state`;
- the identifier of a tag in an entry set (STK-SHP-077).

The limit applies to the string that the writer of the wire form writes, not to the input. The
reader of an identifier adds the namespace `minecraft` to a string without a namespace
(STK-SHP-002). Thus the saved form `"aaa…"` of `minecraft:item_model` with 32758 code units gives
an identifier of 32768 code units, and the reader of the saved form refuses it. With 32757 code
units, the identifier has 32767 code units and is valid.

**STK-SHP-075** (`source_suggested`, wire). A string below a node `nbt`, `saved_nbt` or
`typed_nbt` of the shape file is part of one network NBT. The same applies to each string of a
text (STK-SHP-004) and of the value of an entry of `predicates` of a block predicate. The wire form
of such a string is a String tag. A String tag holds at most 65535 bytes of modified UTF-8
(`nbt.md`, NBT-STR-005). The limit is a number of bytes, not of code units. One UTF-16
code unit takes 1 to 3 bytes. These statements apply to such a string in a component of a stack:

1. The wire form and the bytes of the saved form in NBT cannot hold a longer string, because the
   length of a String tag is an unsigned 16-bit number.
2. The reader of the saved form refuses a value whose wire form has a longer string. This applies to
   JSON, to NBT and to the tree of a command. This is deviation D17.
3. A writer must not write a longer string. It gives an error, and it does not shorten the string.

The limit applies to the string that the writer of the wire form writes, not to the input. The predicate
`minecraft:custom_data` shows the difference. Its saved form can be a compound, and its writer writes the
whole compound as one string of SNBT (REG-FLD-602). A compound with three strings of 30000 letters `x` is
valid NBT. Its SNBT has 90016 bytes, so the reader of the saved form refuses the component. The same
applies to each component that holds such a predicate, for example `minecraft:can_break`,
`minecraft:can_place_on` and `minecraft:lock`.

A saved stack with such a component is a stack that does not decode. D23 and SAVE-CHUNK-001
(`persistence.md`) state the result for a player file and for a block entity.

For example, a key of `minecraft:map_decorations` with 21846 code units `U+30A2` has 65538 bytes,
and the reader of the saved form refuses it. TXT-NBT-006 applies outside a stack, for example to a
text in a data pack file: JSON has no limit there.

**STK-SHP-076** (`source_suggested_black_box_confirmed`, wire). The reader of the wire form gives
each network NBT of a component a quota of 2097152. The network NBT can be the whole component, a
text, or the value of an entry of `predicates` of a block predicate. The charge of a network NBT
is the sum of the charges of its parts in this table:

| Part | Charge |
|------|--------|
| a Byte tag | 9 |
| a Short tag | 10 |
| an Int tag, a Float tag | 12 |
| a Long tag, a Double tag | 16 |
| a String tag with `L` UTF-16 code units | `36 + 2 × L` |
| a Byte array with `N` elements | `24 + N` |
| an Int array with `N` elements | `24 + 4 × N` |
| a Long array with `N` elements | `24 + 8 × N` |
| a List tag with `N` elements | `36 + 4 × N`, and the charge of each element |
| a Compound tag | 48, and the charge of each entry |
| the first entry of a Compound tag with a name of `K` UTF-16 code units | `28 + 2 × K + 36`, and the charge of its value |
| each later entry of that Compound tag with the same name | `28 + 2 × K`, and the charge of its value |

A name that occurs again thus adds its charge and the charge of its value, although the last value
replaces the values before it (`nbt.md`, NBT-CMP-002). Only the number 36 is not repeated. For
example, `{a:1,a:2}` with the entry `a` two times has the charge `48 + (28 + 2 + 36) + 12 + (28 + 2)
+ 12 = 168`. The fixture `docs/spec/fixtures/nbt-binary.json` holds this case. A wrapper of
NBT-LIST-004 has the charge of a Compound tag with one entry.

`L` and `K` count code units, not bytes. The charge of a network NBT starts at 0. It does not
include the charge of another network NBT of the same stack. These statements apply:

1. The reader of the wire form gives a decode error for a network NBT with a charge larger than
   2097152. A charge equal to 2097152 is valid.
2. The reader of the saved form of a stack calculates the charge of each network NBT that the
   writer of the wire form writes for the stack. The reader refuses the stack when one charge is
   larger than 2097152, in NBT and in JSON. This is deviation D17.
3. The quota applies also to a write. A writer of the wire form gives an error for a network NBT with
   a charge larger than 2097152, and it writes no such NBT.

For example, the wire form of `minecraft:custom_data` is one network NBT. The value
`{aaaaaaaaaaaaaaaaaaaaaaaaaa:[{},{},…]}` has a name of 26 code units and a list of 40326 empty
Compound tags. Its charge is `48 + (28 + 52 + 36) + (36 + 4 × 40326) + 48 × 40326 = 2097152`, and
the value is valid. With a name of 27 code units, the charge is 2097154, and each reader refuses
it.

The budget of `nbt-quota.md` does not apply to the reader of the saved form. The budget is an input
of the receiver of a decode unit (NBQ-CFG-001), not a limit of the wire form, and the vanilla client
has no budget. With the defaults of NBQ-CFG-001, the quota of one network NBT always fails before
the budget. Only the sum of the network NBT of a decode unit can exceed the budget first. A stack
with such a sum has a wire form. The server refuses it only when it reads it in a serverbound
packet (NBQ-UNIT-001).

**STK-SHP-078** (`source_suggested_black_box_confirmed`, semantic). A value of a standalone root
(STK-SHP-065) is outside a stack, for example in a data pack file. A root has no wire form, so no
limit of a wire form applies to it. The reader of a root applies these limits:

1. The value of a component inside a root has the limits of that component, as in a stack.
   Examples are an entry of `entity_components` and an entry of `components` of an item predicate.
   Deviation D17 applies to such a value.
2. Outside the value of a component, the shape of a root has no `max`. STK-SHP-074, STK-SHP-075
   and STK-SHP-076 do not apply there.
3. The root `block_predicate` has the node `data_pack_block_predicate`. This node has the fields of
   the node `block_predicate`, with no `max`. Thus the reader accepts each number of entries of
   `predicates` and each length of a string of `state`. The limits 64 and 32767 of STK-SHP-067 and
   STK-SHP-073 apply only to a block predicate in a component.
5. The roots `book_title`, `writable_book_page` and `written_book_page` are each a part of the
   value of a book component. Statement 1 applies to each of them, and statement 2 does not apply.
   Thus a title has at most 32 code units, and a page of a writable book has at most 1024 code
   units (REG-FLD-784, REG-FLD-786). A longer string fails the decode of the item modifier. A page
   of a written book has the page bound of STK-SHP-072 (REG-FLD-785).
4. `entity_predicates`, `entity_components`, the maps of the root `item_predicate` and the root
   `mob_effects_predicate` have no `max` on the number of entries. The keys of a map are different,
   so the number of entries is at most the number of keys that REG-FLD-006 accepts.

An entity predicate has no wire form. Thus no limit of a wire form applies to `entity_predicates`
and to `entity_components`. Experiment E43 shows that the vanilla server loads an entity predicate
with 65 entries of `predicates`, and one with 65 entries of `components`. It also loads a block
predicate with 65 entries of `predicates`, and one with a string of 32768 code units in `state`.

### 8.11 Names and ids that name nothing

**STK-SHP-077** (`source_suggested_black_box_confirmed`, wire). An entry set is a tag of one
registry, or a list of entries of that registry. It has the forms of the block set of STK-SHP-020,
with its registry in place of `minecraft:block`. The key `entry_set` of the shape file gives the
registry of each entry set.

The readers apply these statements to each registry that the shape file names:

- A tag that the registry does not have when the reader reads the value is an error. The reader
  of the saved form gives an error. The reader of the wire form gives a decode error.
- An identifier or a numeric id that names no entry of the registry is an error in each format.
  This is true for each place of the table below, also for a key of a map and for the tag of a
  choice.
- No reader keeps such a name or such an id. Thus a value never holds a tag that the registry does
  not have, or an entry that the registry does not have.

A component type of the kind "network NBT" in the table has a network NBT as its wire form, for
example `minecraft:lock`. Each predicate type of a `predicates` map also has a network NBT as its
wire form (STK-SHP-076). For such a value, a name that names nothing is a decode error of the wire
form.

The table names each registry of the shape file, the kinds of its places, and the component types
that have them. "P:" marks a predicate type. A predicate type occurs in `predicates` of
`minecraft:lock`, `minecraft:can_break` and `minecraft:can_place_on`, and in the predicate types
`container` and `bundle_contents`.

| Registry | Kind: component types | A tag that does not exist | An entry that does not exist | Provenance |
|----------|-----------------------|---------------------------|------------------------------|------------|
| `attribute` | `entry`: `attribute_modifiers`; `entry_set`: P:`attribute_modifiers` | error | error | `source_suggested_black_box_confirmed` |
| `banner_pattern` | `entry_set`: `provides_banner_patterns`; `entry_or_inline`: `banner_patterns` | error | error | `source_suggested_black_box_confirmed` |
| `block` | `entry_set`: `tool`, `can_break`, `can_place_on`; `entry`: the keys of `debug_stick_state` (network NBT) | error | error | `source_suggested_black_box_confirmed` |
| `block_entity_type` | `typed_nbt`: `block_entity_data` | no tag form | error | `source_suggested_black_box_confirmed` |
| `block_transformer` | `entry`: `block_transformer` | no tag form | error | `source_suggested_black_box_confirmed` |
| `consume_effect_type` | the tag of a `choice`: `type` of a consume effect of `consumable` and `death_protection` | no tag form | error | `source_suggested_black_box_confirmed` |
| `damage_type` | `entry`: `damage_type`; `entry_set`: `damage_resistant`, `blocks_attacks` | error | error | `source_suggested_black_box_confirmed` |
| `data_component_predicate_type` | `keys`: `predicates` of an item predicate and of a block predicate | no tag form | error | `source_suggested_black_box_confirmed` |
| `data_component_type` | `keys`: `components` and `predicates` of an item predicate and of a block predicate; `entry`: `hidden_components` of `tooltip_display` | no tag form | error | `source_suggested_black_box_confirmed` |
| `decorated_pot_pattern` | `entry`: `provides_pottery_pattern` | no tag form | error | `source_suggested_black_box_confirmed` |
| `enchantment` | `entry`: the keys of `enchantments` and `stored_enchantments`; `entry_set`: P:`enchantments`, P:`stored_enchantments` | error | error | `source_suggested_black_box_confirmed` |
| `entity_type` | `entry_set`: `equippable`, `mob_visibility`; `typed_nbt`: `entity_data`, `bees` | error | error; for `typed_nbt` on the wire, deviation D18 | `source_suggested_black_box_confirmed`; D18 is `design` |
| `instrument` | `entry_or_inline`: `instrument` | no tag form | error | `source_suggested_black_box_confirmed` |
| `item` | `entry_set`: `repairable`, `items` of an item predicate (network NBT) | error | error | `source_suggested_black_box_confirmed` |
| `jukebox_song` | `entry_or_inline`: `jukebox_playable`; `entry_set`: P:`jukebox_playable` | error | error | `source_suggested_black_box_confirmed` |
| `map_decoration_type` | `entry`: `map_decorations` (network NBT) | no tag form | error | `source_suggested_black_box_confirmed` |
| `mob_effect` | `entry`: each effect instance, `suspicious_stew_effects`, P:`potion_contents`; `entry_set`: the consume effect `minecraft:remove_effects` | error | error | `source_suggested_black_box_confirmed` |
| `painting_variant` | `entry_or_inline`: `painting/variant` | no tag form | error | `source_suggested_black_box_confirmed` |
| `potion` | `entry`: `potion_contents`; `entry_set`: P:`potion_contents` | error | error | `source_suggested_black_box_confirmed` |
| `sound_event` | `entry_or_inline`: each sound event (STK-SHP-029) | no tag form | error | `source_suggested_black_box_confirmed` |
| `trim_material` | `entry_or_inline`: `trim`, `provides_trim_material`; `entry_set`: P:`trim` | error | error | `source_suggested_black_box_confirmed` |
| `trim_pattern` | `entry_or_inline`: `trim`; `entry_set`: P:`trim` | error | error | `source_suggested_black_box_confirmed` |
| `villager_type` | `entry`: `villager/variant`; `entry_set`: P:`villager/variant` | error | error | `source_suggested_black_box_confirmed` |
| `cat_variant`, `cat_sound_variant`, `chicken_variant`, `chicken_sound_variant`, `cow_variant`, `cow_sound_variant`, `frog_variant`, `pig_variant`, `pig_sound_variant`, `wolf_variant`, `wolf_sound_variant`, `zombie_nautilus_variant` | `entry`: the component type `<mob>/variant` or `<mob>/sound_variant` of the same mob | no tag form | error | `source_suggested_black_box_confirmed` |

Each registry name in the table has the namespace `minecraft`. "No tag form" means that no place of
the registry accepts a tag. A tag in such a place is not a valid form (STK-SHP-002). Experiment E42
confirms each cell with the word "error".

For example, the wire form `00 11`, then the 17 bytes of the string `mcrs_none:is_fire`, is a decode
error for `minecraft:damage_resistant`. The saved form `{"types":"#mcrs_none:is_fire"}` is an error.
The wire form `7F` of `minecraft:wolf/variant` is a decode error, because the registry has 9 entries.

### 8.12 Null fields, repeated keys and numbers

**STK-SHP-079** (`source_suggested_black_box_confirmed`, wire). In the saved form in JSON, a field
of a map with the value `null` is an absent field. This applies to each field that a table of
section 8 or a `record` of the shape file lists. The reader takes the default of an optional field.
A necessary field with the value `null` is an error. The saved form in NBT has no `null`.
REG-FLD-011 of `registry-fields.md` states the result of a `null` in an unknown field, in a list, in
the component map and in raw NBT data.

For example, `{"type":null,"duration":3}` of `minecraft:attack_animation` gives `{"duration":3}`.
`{"value":null}` of `minecraft:enchantable` is an error. Experiment E44 confirms this rule.

**STK-SHP-086** (`source_suggested_black_box_confirmed`, wire). A map of the saved form in NBT can
have an absent field. The fixture `docs/spec/fixtures/item-component-absent-fields.json` states the
meaning of each absent field for each release from 1.21.4 to 26.4. An absent field makes a value
not valid only when the field is necessary. The reader gives no error for each other absent field.

Each entry has the key `protocols`: the first and the last protocol of the statement. The list
`fields` has one entry for each field of each `record`. These keys select the field:

- `in` and `name` select a shape: a component type in `types`, a predicate type in `predicates`, or
  a shared shape in `nodes`. They are the keys of the shape file (STK-SHP-065).
- `path` goes from that shape to the field. A step is a field name, `[]` for an element of a list,
  `{}` for a value of a map, or `inline` for the inline form of an entry. In a `choice`, a step is
  the word of the case. With the tag `bool`, it is the index of the case.

The key `absent` states the meaning:

| `absent` | The reader gives |
|----------|------------------|
| `required` | an error, because the field is necessary |
| `empty_bare` | an error, because the field is necessary. The exception is the map `{}`. It is the bare form with no entry |
| `none` | a value in which the field has no value |
| `default` | the value of the key `default`, which has the notation of STK-SHP-065. For a sound, it is a key of the registry `minecraft:sound_event` |
| `other_form` | a value of another form of the component: another case of the `choice`, or the bare form |

The list `kinds` gives the same statement for the maps that are not a `record`: `stack`, `slots`,
`typed_nbt`, `bounds`, and `tag`, which is the tag key of a `choice`. The list `bare` states the
maps that also have a bare form. The value of the field `bare` then stands in place of the map. With
the key `item`, one element of that field stands in place of the map. The two forms of the
properties of a profile are in STK-SHP-025.

One absent field can have different meanings in two releases. In 26.3 and older, `{}` of
`minecraft:consumable` has the sound `minecraft:entity.generic.eat`. In 26.4, it has no sound. A
reader or a writer thus uses the entry of its own release.

A type whose saved form is not a map has no absent field. For example, `{}` of `minecraft:rarity` is
an error in each release. The fields of a text are in `text-component.md`. Experiment E47 confirms
this rule.

**STK-SHP-080** (`source_suggested_black_box_confirmed`, wire). An `int` shape with the key `wire`
and the value `checked` has a check of its range on the wire. The reader of the wire form gives a
decode error for a number out of the range. Three `int` shapes have this key:

- the level of `minecraft:enchantments` and of `minecraft:stored_enchantments` (STK-SHP-015);
- `value` of `minecraft:enchantable`, with the range `1..2147483647`;
- `generation` of `minecraft:written_book_content`, with the range `0..3` (STK-SHP-072).

Thus the wire forms `00` and `FFFFFFFF0F` of `minecraft:enchantable` are decode errors. Experiment
E44 confirms the check of `minecraft:enchantable`, and experiment E46 confirms the check of
`generation`.

**STK-SHP-081** (`source_suggested_black_box_confirmed`, wire). A number from the wire form can be
out of the range of the saved form, because the reader of the wire form does not check that range.
For example, `minecraft:minimum_attack_charge` accepts `-0.0`, `1.5` and a NaN on the wire. The
ranges of floats use the total order of STK-SHP-046.

The writer of the saved form gives an error for such a value, in JSON and in NBT. It must not write
the value, and it must not write a changed value. The writer of the hash also gives an error.
STK-NET-009 refuses a stack with such a component. Experiment E44 confirms the error of the writer
of JSON. The statements on NBT and on the hash have the provenance `source_suggested`.

**STK-SHP-082** (`source_suggested_black_box_confirmed`, semantic). In the saved form in JSON, an
object can have one key two or more times. The object then holds the key one time, with the value
of the last occurrence. The key keeps the position of its first occurrence. The earlier values give
no error, also when they are not valid. This applies to each JSON object of a component, at each
level: a record, a map, and a map of the shape file. REG-ENTRY-008 of `registry.md` states the same
rule for a file of a data pack.

For example, `{"sharpness":0,"sharpness":2}` of `minecraft:enchantments` gives
`{"minecraft:sharpness":2}`. `{"duration":-1,"type":"stab","duration":3}` of
`minecraft:attack_animation` gives `{"type":"stab","duration":3}`. Two different keys that name one
entry, as `sharpness` and `minecraft:sharpness`, are two JSON keys, and STK-SHP-015 applies.
Experiment E45 confirms this rule.

**STK-SHP-083** (`source_suggested_black_box_confirmed`, client agreement). In NBT, a Float tag and
a Double tag never hold `-0.0`. The writer of the saved form in NBT writes `+0.0` for the value
`-0.0`, as the bytes `00000000` of a Float tag. A reader of NBT gives `+0.0` for the bytes of
`-0.0` in a Float tag or a Double tag. This applies to the saved form in NBT and to each network
NBT. The vanilla client reads a network NBT in the same way. A tag from SNBT also never holds
`-0.0` (`snbt.md`, SNBT-VAL-004 and SNBT-PRINT-001).

The writer omits a field with a default before it makes the tag. A field with `-0.0` and the
default `0.0` is not equal to its default (STK-EQ-005). Thus the writer writes that field, with the
tag `0.0f`. A read of that NBT gives the default. For example, the saved form in NBT of
`{"item_damage":{"threshold":1.0,"base":-0.0,"factor":1.0}}` of `minecraft:blocks_attacks` has
`base` as `0.0f`. The saved form in JSON keeps `-0.0`, and the wire form keeps `80000000`
(STK-HSH-009). Experiment E45 confirms this rule.

**STK-SHP-084** (`source_suggested`, wire). `minecraft:dispense_behavior`:

| Field | Saved form | Range | Absent | Wire form |
|-------|------------|-------|--------|-----------|
| `(value)` | a key of the registry `minecraft:dispense_behavior`, or a list of dispense behaviours | a registered key, or a list that REG-FLD-334 allows | necessary | the saved form as one network NBT (STK-TYP-003) |

The list form is the inline form of one entry of that registry. DSP-DAT-003 to DSP-DAT-005 of
`dispenser.md` state the element form, the default value and the order of the behaviours. The
component has no field `type` of its own. A clientbound stack carries the component as every other
component of the wire form does (STK-TYP-003). Limits: none. Equality: two keys are equal when
they are the same key, and two lists are equal when they have equal elements in the same order. A
key and a list are never equal, also when the list has the elements of the entry that the key
names. Thus two stacks that differ in this form do not stack. Prototypes: each prototype has this
component. Most of them have the key `minecraft:default`.

**STK-SHP-087** (`source_suggested_black_box_confirmed`, wire). Some numbers of a stack have a check
of their range, and some have none. The value conversion of NBT-NUM-003 (`nbt.md`) gives no error
for a number out of range. Thus a reader must do the check of this table itself:

| Number | Saved form | Wire form |
|--------|------------|-----------|
| the count of a saved stack | an error out of `1..99` (STK-CNT-006) | STK-CNT-003, STK-CNT-009 |
| the count of an item template | an error out of `1..99` (STK-TPL-002) | STK-CNT-003, STK-CNT-009 |
| the count of an item cost | no saved form | STK-CST-005 |
| `Slot` | an error out of `0..255` (STK-SAV-010, deviation D24) | no wire form |
| an `int` or a `float` of the shape file with a limit | an error out of the range (STK-SHP-001) | no check in the reader of the component, or a decode error with `wire: checked` (STK-SHP-080) |
| a `byte` of the shape file: the amplifier of an effect and `flight_duration` | no check: the low 8 bits (STK-SHP-034) | a decode error, or the nearest limit with `wire: clamp` (STK-SHP-085) |
| an `int`, a `long` or a `float` of the shape file with no limit | no check | no check |

The reader of the wire stack also refuses a stack with a component that has no valid saved form
(STK-NET-009). This applies to a number that the reader of the component does not check.

A number with a check of the saved form is an int of 32 bits, or a float. The reader converts the
tag to that form and then compares it with the range (STK-SHP-002). It must not first reduce the
number to 8 or 16 bits, also when the range fits in 8 bits. The conversion of `Slot` is that of
STK-SAV-010. A VarInt also keeps its 32 bits until the check.

| Number | Tag | Result |
|--------|-----|--------|
| count | Int 300, Short 300 or Double 300 | an error, not 44 |
| count | Int 257 | an error, not 1 |
| count | Int 256, Byte -1 | an error |
| count | Long 4294967297 | 1: the low 32 bits |
| count | Long 4294967596 | an error: the low 32 bits are 300 |
| count | Float 64.5 | 64 |
| `minecraft:max_stack_size` | Int 300, Int 257 | an error |
| a level of `minecraft:enchantments` | Int 256, Int 257 | an error |
| `minecraft:ominous_bottle_amplifier` | Int 256 | an error |
| amplifier of an effect, `flight_duration` | Int 300 or Double 300 | 44 |
| amplifier of an effect, `flight_duration` | Int 256 | 0 |

Experiment E48 confirms the second table, with the count of an item template. The count of a saved
stack has the provenance of STK-CNT-006.

### 8.13 The wire form of each kind of node

**STK-SHP-085** (`source_suggested_black_box_confirmed`, wire). Each node of the shape file
(STK-SHP-065) has one wire form. The kind of the node selects the form. A string node, such as
`"bool"`, is a kind with no keys. An object node has one key that names its kind, and the value of
that key holds the parameters. The table gives the wire form of each kind. A rule of sections 8.1
to 8.12 that states the wire form of a type gives the same bytes as this table.

| Kind | Wire form | Keys that change the wire form | Rules |
|------|-----------|-------------------------------|-------|
| `bool` | one Boolean byte. The writer writes `00` or `01`. The reader takes `00` as false and each other byte as true | none | STK-SHP-002 |
| `int` | VarInt | `wire: checked`: the reader checks `min` and `max`. Without it, `min` and `max` are checks of the saved reader only | STK-SHP-002, STK-SHP-080 |
| `byte` | VarInt with a number in `0..255` | default: a number out of range is a decode error. `wire: clamp`: the reader takes the nearest limit | STK-SHP-034, STK-SHP-065 |
| `fixed_int` | 4 bytes, two's complement, big-endian | none; `colour` and `int_colour` change only the saved reader | STK-SHP-032 |
| `long` | 8 bytes, two's complement, big-endian | none | STK-SHP-055 |
| `float` | 4 bytes, IEEE 754, big-endian | none; `min`, `max`, `min_exclusive` and `any` are checks of the saved reader | STK-SHP-002 |
| `double` | 8 bytes, IEEE 754, big-endian | none | STK-SHP-002 |
| `string` | String (`m`) of `login.md`, section 0.2, with `m` the value of `max`, or 32767 without `max` | `max`; `chars` changes only the saved reader | STK-SHP-032 |
| `name` | an identifier: String (32767) | none | STK-SHP-002 |
| `tag_name` | the identifier of a tag: String (32767), without the `#` | none | STK-SHP-002, STK-SHP-065 |
| `text` | one network NBT of the saved form | none | STK-SHP-002, STK-SHP-004 |
| `nbt` | one network NBT of the compound | none; `saved` changes only the saved form | STK-SHP-043, STK-SHP-065 |
| `unit` | no byte | none | this rule |
| `stack` | one item template | none | STK-TPL-003, STK-TPL-008 |
| `position` | one long of 8 bytes: `x` in the high 26 bits, then `z` in 26 bits, then `y` in the low 12 bits, each in two's complement | none | STK-SHP-039 |
| `word` | VarInt: the id of the word. A list gives each word its index. A map gives each word its value | none | STK-SHP-003, STK-SHP-005 |
| `entry` | VarInt: the numeric id of the entry in the registry that the value names | none | STK-SHP-002, STK-SHP-077 |
| `entry_set` | a tag or a list of entries, as STK-SHP-020 states for a block set | none | STK-SHP-030, STK-SHP-077 |
| `entry_or_inline` | VarInt `id + 1` for an entry of `registry`, or VarInt 0, then the wire form of the node `inline` | without `inline`, VarInt 0 is a decode error; `saved: wire_only` changes only the saved form | STK-SHP-033 |
| `optional` | Boolean `00` for no value, or `01`, then the wire form of the inner node. The reader takes each byte other than `00` as `01` | none | STK-SHP-001, STK-SHP-065 |
| `record` | the wire form of each field, in the order of the file, with no count and no names. A field with a default and without `optional` has no absent form, so the writer always writes it | `held: no`: the field has its bytes, and the reader drops the value. `bare`, `write` and `read` change only the saved form | STK-SHP-001, STK-SHP-065 |
| `use` | the wire form of the named node of the section `nodes` | none | this rule |
| `list` | VarInt: the number of elements, then each element in the wire form of `item` | `max`: a larger number is a decode error. `min` and `single` change only the saved form | STK-SHP-032 |
| `set` | the form of `list` | none | STK-SHP-017 |
| `map` | VarInt: the number of entries, then each entry: the key, then the value, each in the wire form of its node | none | STK-SHP-032 |
| `multimap` | the form of `list` with one record for each value. The record holds its key in the field that `key` names | `max`: a larger number of records is a decode error | STK-SHP-025 |
| `keyed_map` | VarInt: the number of entries, then each entry as `value` selects | `value: own`: the type id as VarInt, then the component in the wire form of its type. `value: predicate`: the parts of an entry of `predicates` of STK-SHP-067. `max`: a larger number of entries is a decode error | STK-SHP-067, STK-SHP-068 |
| `choice` | the tag, then the wire form of the case that the tag selects | `tag: bool`: one Boolean byte. The byte is an index into the list `cases`: `00` selects the case at index 0, and `01` the case at index 1. Thus for each value of STK-SHP-066, the case for `01` is at index 1. The reader takes each byte other than `00` as `01`. A tag with `word`: a VarInt id of the word. A tag with `entry`: the VarInt numeric id of the entry. `saved` changes only the saved reader | STK-SHP-066 |
| `repeat` | `count` elements in the wire form of `item`, with no count before them | `saved: int_array` changes only the saved form | this rule |
| `bounds` | none: a `bounds` node occurs only below `saved_nbt` | none | STK-SHP-065 |
| `saved_nbt` | one network NBT of the saved form of the inner node | none | STK-TYP-003 |
| `typed_nbt` | VarInt: the numeric id of the type in the registry that the node names, then one network NBT of the compound without the key `id` | none | STK-SHP-049 |
| `slots` | VarInt: the number of slots, at most `max`, then each slot as an optional item template | `max` | STK-SHP-053, STK-SHP-054 |

The samples of STK-SHP-065 show these forms:

- `unit`: the wire form of `minecraft:unbreakable` with the value `{}` has no byte.
- `word` with a map: `minecraft:tropical_fish/pattern` with `clayfish`, the id 1281, is `81 0A`.
- `optional` with `stack`: `minecraft:pot_decorations` with a brick in `back` and 3
  `diamond_sword` with `minecraft:damage` 7 in `right` is
  `01 8E09 01 00 00 00 01 B108 03 01 00 03 07 00`.
- `position`: the target `1, -2, 3` of `minecraft:lodestone_tracker` is `0000004000003FFE`.
- `typed_nbt`: `minecraft:entity_data` with a pig starts with `67`, the id of
  `minecraft:pig`, then the network NBT without `id`.
- `saved_nbt`: `minecraft:intangible_projectile` with `{}` is `0A 00`.
- `entry_or_inline`: `minecraft:jukebox_playable` with `minecraft:pigstep` is `10`.
- `repeat` with 4 `fixed_int`: the `id` of `minecraft:profile` is 16 bytes, the four ints in order.
- `multimap`: the `properties` of `minecraft:profile` start with the number of records, and each
  record has `name`, `value` and an optional `signature`.

Provenance: `source_suggested_black_box_confirmed` for each kind that a sample uses. The `held`
row is `source_suggested`.

## 9. Intentional deviations

**D1.**

- **Rule**: STK-NET-004.
- **Reference**: the reference reader accepts two patch entries for one component type. The last
  value entry wins, and a removal entry wins over a value entry.
- **Visible to the client**: no. The vanilla server writes each component type one time.

**D2.**

- **Rule**: STK-CNT-005 and STK-CMP-005.
- **Reference**: the reference writer of the wire stack does not check the count or the range of a
  component. The reference reader of the wire stack accepts a count larger than 99.
- **Visible to the client**: yes, when a server sends such a stack. The client shows the count,
  and its next `set_creative_mode_slot` packet for that stack fails at the server.

**D3.**

- **Rule**: STK-CNT-009 and STK-CNT-001.
- **Reference**: the reference reader of the wire stack and of the wire stack that is not empty
  accepts each positive VarInt as the count. The stack then holds that count. One operation of the
  reference also gives a count larger than 99: a trade whose `given_item_modifier` sets such a count
  (U6). The vanilla server then sends that stack in the `merchant_offers` packet.
- **mcrs**: each of the two readers gives a decode error for a count larger than 99. Reason: a
  reader must not accept a value that the writer of the saved form cannot write (STK-CNT-004).
- **Visible to the client**: no for the vanilla client, because mcrs sends no such count
  (STK-CNT-005). The vanilla server sends no count larger than 99 in normal play. A vanilla server
  with a data pack trade of U6 can send one. A client of mcrs then gets a decode error of that
  packet.
- **Bug reference**: none.
- **Test**: a wire stack with the count field 100 gives a decode error. A differential test does not
  compare a wire stack with a count field larger than 99.

**D4.**

- **Rule**: STK-NET-010.
- **Reference**: the reference reader accepts a component that uses fewer bytes than its length.
  It ignores the bytes that remain inside the length.
- **mcrs**: the reader of the wire stack with length prefix gives a decode error for such a
  component. Reason: a strict reader refuses input that no conforming writer produces.
- **Visible to the client**: no. The vanilla client writes the exact length.

**D5.**

- **Rule**: STK-SHP-015.
- **Reference**: the reference reader of the wire form of `minecraft:enchantments` accepts the
  level 0. In the wire stack with length prefix, the check of STK-NET-009 then rejects the stack.
- **mcrs**: the reader of the wire form gives a decode error for the level 0 in each format that
  carries the component. Reason: a strict reader refuses input that no conforming writer produces.
- **Visible to the client**: no. The vanilla client and the vanilla server write no level 0.

**D6.**

- **Rule**: STK-SHP-025.
- **Reference**: the reference reader of the map form of the properties checks only the number of
  keys. It accepts more than 16 properties in total, a name longer than 64 code units and a value
  longer than 32767 code units. The writers of the saved form, of the hash and of the wire form
  then fail for that component.
- **mcrs**: the reader of the map form gives an error for such a value. Reason: a reader must not
  accept a value that no writer can write.
- **Visible to the client**: no. The vanilla client and the vanilla server write only the list
  form. A data pack, a command or a save file with such a map form gets an error in mcrs. In the
  reference, the stack fails later, when the game saves it or sends it.
- **Bug reference**: none.
- **Test**: a differential test does not compare a map form that is outside these limits.

**D7.**

- **Rule**: STK-SHP-025 and STK-HSH-004.
- **Reference**: the reference keeps the saved form and the hash of a profile in a cache. It finds
  an entry of the cache by equality (STK-SHP-027). Thus a profile can get the saved form and the
  hash of an earlier equal profile with a different order of groups. The result depends on the
  profiles that the process encoded before. The vanilla client and the vanilla server each have
  their own cache. The wire form does not use the cache.
- **mcrs**: the saved form and the hash of a profile come only from that profile. Reason: a result
  must not depend on earlier values.
- **Visible to the client**: only for two equal profiles with different orders of groups. The
  client can then send the hash of the other order. The hashed stack does not match, and the
  server sends the slot again (`inventory-transactions.md`). A vanilla server gives the same result
  when its cache holds the other order. The game makes such a pair only from a command, a data pack
  or a save file.
- **Bug reference**: none.
- **Test**: in the fixture `item_plain`, the second profile of two equal profiles has the saved
  form and the hash of the first. A differential test compares only the wire form of such a
  profile.

**D8.**

- **Rule**: STK-SHP-034 and STK-PAT-007.
- **Reference**: the reference finds two effect instances equal when only `hidden_effect` is
  different. The reference keeps the saved form and the hash of `minecraft:potion_contents` and
  `minecraft:consumable` in a cache, as D7 states for a profile. Thus an effect instance can get
  the saved form and the hash of an earlier instance with another hidden effect.
- **mcrs**: two effect instances are equal only when their `hidden_effect` values are also equal.
  The saved form and the hash come only from the value. Reason: STK-PAT-007 compares saved forms,
  and `hidden_effect` is a field of the saved form.
- **Visible to the client**: only for two effect instances that differ only in `hidden_effect`.
  A value of `minecraft:potion_contents` has no hidden effect (STK-SHP-042).
- **Bug reference**: none.
- **Test**: a differential test does not compare two such values in one process.

**D9.**

- **Rule**: STK-SHP-054.
- **Reference**: the reference reader of the wire form of `minecraft:container` keeps each element
  `00` at the end of the list. The value then has more slots than its saved form states. The
  reference finds it not equal to the value without those slots, but the two values have one saved
  form and one hash.
- **mcrs**: the reader drops each element `00` at the end of the list. Reason: a value must have
  one saved form, one wire form and one hash.
- **Visible to the client**: no. The vanilla client and the vanilla server write no element `00` at
  the end of the list.
- **Bug reference**: none.
- **Test**: a differential test compares the saved form and the hash of such a value, not the wire
  form that the reference writes again.

**D10.**

- **Rule**: STK-SHP-058.
- **Reference**: the reference reader of the wire form of `minecraft:fireworks` accepts each VarInt
  as `flight_duration`. The writer of the saved form then gives an error for a number larger than
  255. It writes a negative number as its low 8 bits.
- **mcrs**: the reader of the wire form gives a decode error for a number out of `0..255`. Reason: a
  strict reader refuses input that no conforming writer produces.
- **Visible to the client**: no. The vanilla client and the vanilla server write no such number.
- **Bug reference**: none.
- **Test**: a differential test does not compare a wire form with such a number.

**D11.**

- **Rule**: STK-TPL-010 and STK-CST-009.
- **Reference**: the reference puts no limit on the depth of nested item templates in the wire
  form and in the JSON form. Only the size of the packet or of the file limits the depth. Thus the
  reference can hold and write a stack with an NBT depth larger than 512 (STK-TPL-009). Its NBT
  reader then refuses each file that holds that stack.
- **mcrs**: each reader of a stack refuses a stack with an NBT depth larger than 512. The count
  is the same for each kind of nesting. Reason: a reader must not overflow its stack. Each stack
  must also have a saved form that the NBT reader can read again.
- **Visible to the client**: no. A stack of normal play has an NBT depth far below 512. Only a
  command, a data pack or a modified client can make a deeper stack.
- **Bug reference**: none.
- **Test**: each stack of the boundary table of STK-TPL-010 gives the result of the table. The test
  reads each stack as a wire stack, as a wire stack with length prefix, and as a saved stack in NBT
  and in JSON. A bundle chain of 100000 levels in one wire stack gives a
  decode error, and the reader does not overflow its stack. A differential test does not compare a
  refused stack with the result of the game.

**D12.**

- **Rule**: STK-CNT-009 and STK-TPL-004.
- **Reference**: the reference reader of the wire form of an item template accepts each count that
  is not 0. The item template then holds that count. A stack that someone makes from an item
  template with a negative count is the empty stack. In the wire stack with length prefix, the
  check of STK-NET-009 refuses a stack with an item template whose count is out of `1..99`.
- **mcrs**: the reader gives a decode error for a negative count and for a count larger than 99.
  Reason: a writer must not write a count out of `1..99`, and such a count has no saved form.
- **Visible to the client**: no. The vanilla client and the vanilla server write no such count.
- **Bug reference**: none.
- **Test**: the wire forms of an item template with the counts -1 and 100 give a decode error. A
  differential test does not compare such a wire form.

**D13.**

- **Rule**: STK-SHP-002 and STK-SHP-047.
- **Reference**: the reference reader of the saved form in JSON removes the fraction of a number.
  It then keeps the low 32 bits of the exact value for an int, and the low 64 bits for a long. Thus
  `18446744073709551617` gives the long 1, `-9223372036854775809` gives the long
  9223372036854775807, and `1e400` gives the long 0 and the int 0.
- **Reference, a number too large for a double**: the int and the long keep their low bits, as
  above. Thus `1e400` gives the int 0 and the long 0 (experiment E46). A float or a double gets an
  infinity, with the provenance `source_suggested`.
- **mcrs**: the JSON reader reads a number out of the range -2^63 to 2^64 − 1 as a double. The int
  or the long then comes from the double, as STK-SHP-002 states for a Double tag. Thus
  `18446744073709551617` gives the long 9223372036854775807 and the int 2147483647, and
  `-9223372036854775809` gives the long -9223372036854775808. The reader also reads a number with a
  fraction or an exponent as the nearest double. Thus such a number with more than 15 significant
  digits can give different low bits. Reason: the JSON reader of mcrs holds a number in at most 64
  bits.
- **mcrs, a number too large for a double**: a number whose absolute value rounds to an infinity
  as a double is an error of the reader, for each numeric field. Thus `1e400` is an error. A number
  that rounds to zero is not an error. Reason: the JSON reader of mcrs cannot hold such a number.
- **Visible to the client**: no. The JSON form is not on the wire, and the vanilla writers write no
  such integer. Only a hand-written resource pack file or text can hold one. A data pack file
  follows REG-FLD-007.
- **Bug reference**: none.
- **Test**: the case of the fixture `item_plain` with the seed `18446744073709551617` expects the
  seed 9223372036854775807. The `map_id` `18446744073709551617` gives 2147483647. The seed
  `1e400` and the `map_id` `1e400` are errors. A differential
  test does not compare such a number, or a number with a fraction or an exponent and more than
  15 significant digits, with the result of the game.

**D14.**

- **Rule**: STK-SHP-062.
- **Reference**: the reference reader of the wire form of `minecraft:painting/variant` reads the
  VarInt 0, then an inline painting variant. That value has no saved form and no hash. In the wire
  stack with length prefix, the check of STK-NET-009 then refuses the stack. In each other packet,
  the vanilla client keeps the value.
- **mcrs**: the reader of the wire form gives a decode error for the VarInt 0 in each format that
  carries the component. Reason: a reader must not accept a value that the writer of the saved form
  and the hash cannot write.
- **Visible to the client**: no. The vanilla client and the vanilla server make a painting variant
  of an item only from its saved form, which has no inline form. Thus they write no VarInt 0.
- **Bug reference**: none.
- **Test**: a wire form `00` of `minecraft:painting/variant` gives a decode error. A differential
  test does not compare a wire form with the VarInt 0.

**D15.**

- **Rule**: STK-SHP-063.
- **Reference**: the reference adds the channel sums and the total weight as signed 32-bit
  integers, and a sum out of that range wraps. A product of one effect instance is at most
  256 × 255 = 65280. Thus a wrap needs at least 32897 effect instances that take part.
- **mcrs**: each sum is an exact integer. Reason: a wrapped sum gives a colour without meaning, or
  a negative channel.
- **Visible to the client**: yes, only for a value with such a number of effect instances. The
  colour of the icon then differs. The vanilla client and the vanilla server make no such value.
- **Bug reference**: none.
- **Test**: a differential test does not compare a value whose sums are out of the range of a
  signed 32-bit integer.

**D16.**

- **Rule**: STK-SHP-005.
- **Reference**: the reference reader of the wire form gives a name for an id that is not in a list
  of names. The name depends on the list:

  | List | Name for an id out of the list |
  |------|--------------------------------|
  | `llama/variant`, `parrot/variant`, `salmon/size`, `mooshroom/variant` | the name with the nearest id: the id 0 for a negative id, the largest id for a larger id |
  | `horse/variant` | the name with the id `i` mod 7, where the result is in `0..6` |
  | each other list, also for an id in a gap of `rabbit/variant` or `tropical_fish/pattern` | the name with the id 0 |

  The reference reader gives no decode error for such an id.

- **mcrs**: the reader of the wire form gives a decode error for such an id. Reason: a strict reader
  refuses input that no conforming writer produces.
- **Visible to the client**: no. The vanilla client and the vanilla server write no such id.
- **Bug reference**: none.
- **Test**: each case of `docs/spec/fixtures/item-component-wire-reads.json` gives a decode error. A
  differential test does not compare the value that the reference reader gives for such an id.

**D17.**

- **Rule**: STK-SHP-073, STK-SHP-074, STK-SHP-075, STK-SHP-076 and STK-SHP-078.
- **Reference**: the reference reader of the saved form has no limit for these values:
  - `author` of `minecraft:written_book_content`, each string of `state` of a block predicate, and
    the number of entries of `predicates` of a block predicate. The reference reader of the wire
    form applies the limits 32767, 32767 and 64.
  - each string with the wire form String (32767) and without a `max` in the shape file
    (STK-SHP-074).
  - each string of a network NBT (STK-SHP-075), from JSON, from a command and as the SNBT of a
    predicate `minecraft:custom_data`.
  - each network NBT with a charge larger than the quota (STK-SHP-076).

  Thus a value above a limit is a valid saved form. For a value of the first three kinds, the
  reference writer of the wire form gives an error. For a string of a network NBT, the reference
  writer of the wire form gives an error, and the connection of the player closes. The save
  succeeds, but the file has the empty string in place of the long string (NBT-DEV-003 of `nbt.md`). The next
  load of a custom name is then empty. The next load of a predicate `minecraft:custom_data` drops the
  predicate, so a `minecraft:can_break` accepts more blocks than before. E49 confirms these results. For a network NBT above the quota, the
  reference writer of the wire form writes it, and the reference reader of the wire form gives a
  decode error.
- **mcrs**: the reader of the saved form of a stack refuses each value above a limit. Thus the
  reader refuses each value that has no wire form. Reason: a stack with a valid saved form must have
  a wire form, as STK-NET-009 states for the other direction. The value of a component inside a
  standalone root, for example in a data pack file, has the same limits (STK-SHP-078). A block
  predicate or a text in a data pack file, for example in a loot condition, has no wire form.
  STK-SHP-078 and `text-component.md` state their limits.
- **Visible to the client**: no. The vanilla client cannot read such a value. The vanilla server
  cannot send a value of the first three kinds. It can send a network NBT above the quota, and the
  vanilla client then gives a decode error. The author of a data pack sees a load fault for the
  value of a component above a limit, where the vanilla server loads the file.
- **Bug reference**: none.
- **Test**: each case of the key `no_wire_form` of `docs/spec/fixtures/item-component-samples.json`
  is an error of the reader of the saved form. A differential test does not compare such a saved
  form. A differential test does not load a data pack file with the value of a component above a
  limit.

**D18.**

- **Rule**: STK-SHP-049 and STK-SHP-077.
- **Reference**: the reference reader of the wire form of entity data reads a numeric id that names
  no entity type as `minecraft:pig`. This is true for a negative id and for an id after the last
  entity type. `minecraft:entity_data` and the entity data of an occupant of `minecraft:bees` use
  this reader. The reader of the saved form gives an error for an identifier that names no entity
  type.
- **mcrs**: the reader of the wire form gives a decode error for such an id. Reason: each other
  reader of a numeric id refuses an id that names no entry. A reader must not change such an id
  into a different entity type.
- **Visible to the client**: no. The vanilla client and the vanilla server write only the ids of
  entity types.
- **Bug reference**: none.
- **Test**: each case of the key `decodes` of `docs/spec/fixtures/item-unknown-names.json` gives a
  decode error. A differential test does not compare the value that the reference reader gives for
  such an id.

**D19.**

- **Rule**: STK-CST-005.
- **Reference**: the reference reader of the item cost accepts each VarInt as the count, and it
  accepts the item air. For a count of 0 or less and for the item air, the stack of the item cost is
  the empty stack.
- **mcrs**: the reader gives a decode error for the item air and for a count out of `1..99`.
  Reason: an item cost is a price of at least one item, and its stack must have a valid count
  (STK-CNT-001).
- **Visible to the client**: no for the vanilla client, because mcrs writes no such item cost. The
  vanilla server sends no item cost with the item air or with a count below 1. The trade data and
  the saved form of an offer refuse the item air and a count below 1. The saved form of an offer
  accepts each positive count. Thus an operator can give a villager an offer with a price of 100
  items through a command or a save file. The vanilla server then sends that count, and a client of
  mcrs gets a decode error of the packet.
- **Bug reference**: none.
- **Test**: the item costs `8C08 00 00`, `8C08 64 00` and `00 01 00` each give a decode error. A
  differential test does not compare such an item cost.

**D20.**

- **Rule**: STK-CST-006.
- **Reference**: the reference reader of the item cost keeps each listed component, also two listed
  components of one component type. The match then needs each of the two. The stack of the item
  cost has the last of the two.
- **mcrs**: the reader gives a decode error. Reason: the list states one expected component for
  each component type. Its saved form is a map, which cannot hold two values for one key.
- **Visible to the client**: no. The vanilla server writes each component type one time, because
  each item cost that it sends comes from a saved form.
- **Bug reference**: none.
- **Test**: the item cost `8B08 01 02 01 10 01 10` gives a decode error. Its two listed components
  are equal. A differential test does not compare such an item cost.

**D21.**

- **Rule**: STK-SHP-072 and STK-NET-009.
- **Reference**: the check of STK-NET-009 in the reference writes the saved form of each component,
  and that writer does not apply the page bound. Thus the check accepts a written book with a page
  above the bound. The reference then saves that stack, and its reader of the saved form refuses
  the page. The provenance of this statement is `source_suggested`.
- **mcrs**: the check of STK-NET-009 refuses a stack with a page above the bound. Reason: a stack
  that a reader accepts must have a saved form that the reader can read again.
- **Visible to the client**: no. The vanilla client signs a book from pages of at most 1024 code
  units, which are below the bound. The resolution of a page keeps the old page when the result is
  above the bound. Only a modified client can send such a page.
- **Bug reference**: none.
- **Test**: a wire stack with length prefix that holds a written book with a page of 32766 `a`
  gives a decode error. A differential test does not compare such a stack.

**D22.**

- **Rule**: STK-HSH-008, item 1.
- **Reference**: the server closes the connection with the reason `disconnect.packetError`. The
  order in which the server checks the value entries of condition 5 is not fixed. When another
  value entry has a different hash, the result is either this close or no match.
- **mcrs**: the stacks do not match. Reason: a component without a hash cannot be equal to a hash,
  and `inventory-transactions.md` states the result of a mismatch.
- **Visible to the client**: no for the vanilla client, because it does not get into this state
  (STK-HSH-008, item 2). A client that is not the vanilla client gets the stack of the server
  instead of a close.
- **Bug reference**: none.
- **Test**: a differential test does not compare a click whose hashed stack has a value entry of
  `minecraft:map_post_processing`.

**D23.**

- **Rule**: STK-SAV-006 and STK-CNT-006.
- **Reference**: a reader of a world file drops the patch entry that it cannot read and keeps the
  stack. It gives the count 1 to a stack with a wrong count. It repairs an invalid side text of a
  sign (STK-SAV-006). It drops a stack with an unknown item. The next save writes the file without
  the values that it dropped or repaired.
- **mcrs**: the reader refuses the stack. An unreadable stack makes the player file unreadable
  (SAVE-PLAYER-001), and no later save writes over that file. A block entity loads
  with no stack in that slot, and keeps the compound of the stack as it is written (SAVE-CHUNK-001). Reason: a load must not lose an item of a player with only a line in
  the log.
- **Visible to the client**: yes. The player joins as a new player, and the log names the file.
- **Bug reference**: none.
- **Test**: a differential test uses no saved stack with an unknown name or with a wrong count.

**D24.**

- **Rule**: STK-SAV-010.
- **Reference**: a `Slot` out of `0..255` keeps its low 8 bits. Thus `257`, `257.0d`, `-255` and
  `4294967297L` give the slot 1. A Float or a Double out of the range of an int first becomes the
  nearest limit of that range, so `4294967297.0d` gives 255. Not a number gives 0.
- **mcrs**: the reader gives an error and no stack. Reason: such a number names no slot. The low bits
  put the stack into a slot that the file does not name, and the stack can replace a valid stack
  there.
- **Visible to the client**: yes, only for a value that a tool or a command wrote. For example, a
  campfire with one stack in `Slot:257` is empty.
- **Bug reference**: none.
- **Test**: a differential test uses no `Slot` out of `0..255`. A negative Byte tag is not out of the
  range.

## 10. Unresolved

- **Q10**: STK-SHP-062 and STK-SHP-069. The two component types have an inline case on the wire and
  no inline case in the saved form. The reader of `minecraft:painting/variant` gives a decode error
  for the VarInt 0 (deviation D14). The reader of `minecraft:jukebox_playable` reads the inline song,
  and STK-NET-009 then refuses the stack. Must the two readers agree? The owner decides which rule
  applies to both.
- **Q9**: STK-SHP-002. The four integer component types are signed 32-bit integers in the game.
  Does this project keep 32 bits, or use a smaller type with a deviation as D3?
- **U4**: STK-SHP-042. What the vanilla client does with a hidden effect in the wire form of
  `minecraft:potion_contents`: it keeps the effect, drops it or fails.
- **U5**: STK-TPL-009. A file holds a stack below its own root, for example in the inventory of a
  player or in a block entity of a chunk. The NBT reader of the file counts from the root of the
  file. Thus it can refuse a file with a stack that STK-TPL-010 accepts. What does the writer of
  such a file do with that stack? The document of each file decides.
- **U6**: STK-CNT-008. A trade of a merchant can have a `given_item_modifier` that sets a count
  larger than 99, for example with `set_count`. The reference keeps that count in the result of
  the offer and sends it in the `merchant_offers` packet. The writer of the saved form of that
  offer reports an error (STK-CNT-004). Does the document of trades limit the count, or does the
  merchant get no such offer?
- **U7**: STK-CST-005 and D19. The saved form of an offer accepts each positive count of an item
  cost. A command or a save file can thus give a merchant a price larger than 99 items. The reader
  of the item cost refuses that count. Does the document of trades limit the count, or does the
  merchant get no such offer?
- **U8**: D13 and `text-component.md`, TXT-JSN-004. TXT-JSN-004 keeps the low 32 bits of each
  integer of an int field of a text, with no limit of 64 bits. D13 gives the nearest limit for a
  number out of the range -2^63 to 2^64 − 1, and the nearest double for more than 15 significant
  digits. Does D13 also apply to a text, or does the reader of a text keep the exact value?
- **U9**: STK-SHP-051. The selected element of `minecraft:bundle_contents` has no rule.
  `bundle.md` states the weight, the condition of strict validation (BND-WGT-004) and the writes
  into the entries only.

## 11. Experiments

Each experiment ran against the game version of `assets/minecraft/version.json`. The fixture of an
experiment holds its raw output.

**E26.** Rules: STK-SHP-022, STK-SHP-024, STK-SHP-025, STK-SHP-026, STK-SHP-027 and STK-HSH-004.

Steps:

1. Add each case of the table below to the input of the fixture `item_plain` of `tools/fixtures.json`.
2. Write the fixture again with `tools/vanilla-oracle`.
3. For a case of the kind "value", read the JSON, the NBT, the wire form and the hash.
4. For a case of the kind "error", read the rejection.
5. For a case of the kind "decode", give the wire form to the reader. Read the JSON of the result.
6. For a case of the kind "decode error", give the wire form to the reader. Read the decode error.

The fixture keeps the cases of the four kinds in its lists `values`, `errors`, `decodes` and
`decode_errors`. The field `kind` of a case gives the component type.

| Component type | Kind | Input | Rule |
|----------------|------|-------|------|
| `map_decorations` | value | `{"m1":{"type":"minecraft:player","x":1.5,"z":-2.5,"rotation":90.0}}` | STK-SHP-022 |
| `map_decorations` | value | `{"":{"type":"red_x","x":1,"z":-2,"rotation":-45,"extra":true}}` | STK-SHP-022 |
| `map_decorations` | value | `{"a":{"type":"minecraft:target_x","x":0.0,"z":0.0,"rotation":0.0},"b":{"type":"minecraft:banner_red","x":-1.0E300,"z":1.0E-300,"rotation":359.5}}` | STK-SHP-022 |
| `map_decorations` | error | `{"m1":{"type":"minecraft:player","x":1.0,"z":2.0}}` | STK-SHP-022 |
| `map_decorations` | error | `{"m1":{"type":"minecraft:player","x":"1","z":2.0,"rotation":0.0}}` | STK-SHP-022 |
| `map_decorations` | error | `[]` | STK-SHP-022 |
| `profile` | value | `"Notch"` | STK-SHP-024 |
| `profile` | value | `""` | STK-SHP-024 |
| `profile` | value | `{}` | STK-SHP-024 |
| `profile` | value | `{"id":[1,2,3,4],"name":"Steve"}` | STK-SHP-024 |
| `profile` | value | `{"id":[1.9,2,3,4]}` | STK-SHP-024 |
| `profile` | value | `{"name":"abcdefghijklmnop","unknown":1,"model":"slim"}` | STK-SHP-024 |
| `profile` | value | `{"id":[1,2,3,4],"name":"Steve","properties":[{"name":"x","value":"1"},{"name":"textures","value":"t"},{"name":"x","value":"2"}]}` | STK-SHP-025 |
| `profile` | value | `{"name":"Steve","properties":{"textures":["v1","v2"]}}` | STK-SHP-025 |
| `profile` | value | `{"name":"Steve","properties":[{"name":"x","value":"1"},{"name":"textures","value":"t"}]}` | STK-SHP-027 |
| `profile` | value | `{"name":"Steve","properties":[{"name":"textures","value":"t"},{"name":"x","value":"1"}]}` | STK-SHP-027 |
| `profile` | value | `{"name":"Steve","properties":[{"name":"x","value":"1"},{"name":"x","value":"2"}]}` | STK-SHP-027 |
| `profile` | value | `{"name":"Steve","properties":[{"name":"x","value":"2"},{"name":"x","value":"1"}]}` | STK-SHP-027 |
| `profile` | value | `{"id":[1,2,3,4],"name":"steve"}` | STK-SHP-027 |
| `profile` | value | `{"name":"Steve","properties":[{"name":"x","value":"1"}]}` | STK-SHP-027 |
| `profile` | value | `{"name":"Steve","properties":[{"name":"x","value":"1","signature":"s"}]}` | STK-SHP-027 |
| `profile` | value | `{"name":"Steve","properties":[{"name":"x","value":"1"}],"model":"slim"}` | STK-SHP-027 |
| `profile` | error | `{"id":[1,2,3]}` | STK-SHP-024 |
| `profile` | error | `{"id":"00000001-0000-0002-0000-000300000004"}` | STK-SHP-024 |
| `profile` | error | `{"name":"é"}` | STK-SHP-024 |
| `profile` | error | `{"model":"default"}` | STK-SHP-024 |
| `profile` | error | a list form with 17 properties `{"name":"p","value":"v"}` | STK-SHP-025 |
| `profile` | error | a list form with one property whose name has 65 code units | STK-SHP-025 |
| `profile` | error | a map form with the 17 keys `"a"` to `"q"`, each with the value `[]` | STK-SHP-025 |
| `profile` | decode | `00 01 05 5374657665 01 00000001 00000002 00000003 00000004 00 00 00 00 00` | STK-SHP-026 |
| `profile` | decode | `00 00 00 03 01 78 01 31 00 08 7465787475726573 01 74 00 01 78 01 32 00 00 00 00 00` | STK-SHP-025 |
| `profile` | decode error | `00 00 00 11` | STK-SHP-026 |

Results:

- The game accepts each case of the kind "value". It rejects each case of the kind "error".
- The wire form of each value of `minecraft:map_decorations` is the network NBT of its saved form.
- The case with the key `""` keeps the empty key. It gives the type `minecraft:red_x`, the
  numbers `1.0`, `-2.0` and `-45.0`, and no key `extra`.
- The game writes the keys of a compound of `minecraft:map_decorations` in an order that is
  different from the order of the input.
- `"Notch"` and `""` give a partial profile with only a name. `{}` gives a partial profile with no
  field.
- `{"id":[1.9,2,3,4]}` gives the UUID of the ints `1, 2, 3, 4`.
- The saved form of the full profile without properties has no key `properties`.
- The saved form of the case with the key `unknown` has no key `unknown`. Its wire form ends with
  `01 01`, the model `slim`.
- The input `x=1, textures=t, x=2` gives the list `x=1, x=2, textures=t` in each format.
- The map form `{"textures":["v1","v2"]}` gives the list form with two properties.
- The first case of the kind "decode" gives a saved form with the keys `name` and `id`. As a
  tree, this saved form is equal to the saved form of the full profile with the same values.
- The second case of the kind "decode" has the properties `x=1, textures=t, x=2` on the wire. It
  gives the list `x=1, x=2, textures=t`.
- The case `textures=t, x=1` gives the saved form and the hash of the case `x=1, textures=t`
  before it. Its wire form keeps the order `textures=t, x=1`. Thus the game gives a profile the
  saved form and the hash of an earlier equal profile (D7).
- Four later cases each differ from an earlier case in one condition: the order in a group, the
  case of the name, the signature or the skin patch. Each of the four cases keeps its own saved
  form. Thus the game does not find it equal to the earlier case.
- The saved form of the first case of the kind "decode" has the keys in a different order from
  the full profile with the same values. Thus the game does not find a partial profile and a full
  profile equal.
- The case of the kind "decode error" gives a decode error for 17 properties.

**E27.** Rule: STK-SHP-029, the read of a `range` that is not a valid float.

Steps:

1. Add each case of the table below to the input of the fixture `item_plain` of
   `tools/fixtures.json`. Each case has the kind "value" and the component type `equippable`.
2. Write the fixture again with `tools/vanilla-oracle`.
3. For each case, read the JSON, the NBT, the wire form and the hash.

The fixture keeps the cases in its list `values`. Each input is
`{"slot":"head","equip_sound":{"sound_id":"minecraft:item.armor.equip_generic","range":R}}`, with
the value `R` of the table.

| `R` | Kind of the value |
|-----|-------------------|
| `"x"` | a string |
| `"2.5"` | a string of a number |
| `[1.0]` | a list |
| `{"a":1.0}` | a map |

Results:

- The game accepts each case.
- Each case gives the same JSON, NBT, wire form and hash. The inline sound event has the
  `sound_id` of the input and no `range`.
- The wire form of the sound event is `00`, then `sound_id` as String (32767), then `00` for no
  range.

**E28.** Rules: STK-SHP-032 to STK-SHP-044 and STK-SHP-046.

Steps:

1. Add each case of the table below to the input of the fixture `item_plain` of `tools/fixtures.json`.
2. Write the fixture again with `tools/vanilla-oracle`.
3. For a case of the kind "value", read the JSON, the NBT, the wire form and the hash.
4. For a case of the kind "error", read the rejection.
5. For a case of the kind "decode", give the wire form to the reader. Read the JSON of the result.

The fixture keeps the cases of the three kinds in its lists `values`, `errors` and `decodes`. The
field `kind` of a case gives the component type.

| Component type | Kind | Input | Rule |
|----------------|------|-------|------|
| `dyed_color` | value | `[2.0,-0.1,0.5]` | STK-SHP-032 |
| `custom_model_data` | value | `{}` | STK-SHP-036 |
| `custom_model_data` | value | `{"floats":[1,-0.5],"flags":[false],"strings":["","a b"],"colors":[[1.0,0.0,0.0],255]}` | STK-SHP-036 |
| `block_state` | value | `{"facing":"north","half":"top","waterlogged":"false"}` | STK-SHP-038 |
| `block_state` | value | `{"no_such_property":"any text"}` | STK-SHP-038 |
| `lodestone_tracker` | value | `{"target":{"dimension":"overworld","pos":[33554431,2047,-33554432]},"tracked":true}` | STK-SHP-039 |
| `lodestone_tracker` | value | `{"target":{"dimension":"mcrs:custom","pos":[0,4096,-1]}}` | STK-SHP-039 |
| `lodestone_tracker` | value | `{"tracked":false}` | STK-SHP-039 |
| `trim` | value | `{"material":{"palette_id":"mcrs:pal","description":"Pal","extra":1},"pattern":"coast"}` | STK-SHP-040 |
| `potion_contents` | value | `"minecraft:water"` | STK-SHP-041 |
| `potion_contents` | value | `{"custom_effects":[{"id":"minecraft:speed"}]}` | STK-SHP-041 |
| `potion_contents` | value | `{"custom_effects":[{"id":"minecraft:speed","amplifier":3,"duration":40,"hidden_effect":{"amplifier":1,"duration":200,"hidden_effect":{"duration":600}}}]}` | STK-SHP-042 |
| `potion_contents` | value | `{"custom_effects":[{"id":"minecraft:speed","show_particles":false}]}` | STK-SHP-041 |
| `potion_contents` | value | `{"custom_effects":[{"id":"minecraft:speed","amplifier":255},{"id":"minecraft:speed","amplifier":256},{"id":"minecraft:speed","amplifier":300},{"id":"minecraft:speed","amplifier":-1}]}` | STK-SHP-034 |
| `potion_contents` | value | `{"custom_name":""}` | STK-SHP-041 |
| `suspicious_stew_effects` | value | `[{"id":"minecraft:speed","duration":-5},{"id":"minecraft:speed","duration":0}]` | STK-SHP-044 |
| `instrument` | value | `{"sound_event":"minecraft:entity.item.break","use_duration":0.0,"range":3.4028235E38,"durability_damage":0,"description":""}` | STK-SHP-046 |
| `custom_data` | value | `{}` | STK-SHP-043 |
| `custom_data` | value | `"{}"` | STK-SHP-043 |
| `custom_data` | value | `"{a:1b,b:2s,c:3,d:4L,e:5.0f,f:6.0d,g:\"x\",h:[I;1,2],i:[B;1b],j:[L;1L],k:[],l:{m:[1,2]},n:true}"` | STK-SHP-043 |
| `custom_data` | value | `{"a":1,"b":1.5,"c":true,"d":"x","e":[1,2],"f":{},"g":300,"h":3000000000}` | STK-SHP-043 |
| `custom_data` | value | `"{mixed:[1b,\"a\",{}]}"` | STK-SHP-043 |
| `consumable` | value | `{"on_consume_effects":[{"type":"apply_effects","effects":[{"id":"minecraft:haste","amplifier":7,"duration":77,"hidden_effect":{"amplifier":1,"duration":200}}]}]}` | STK-SHP-042 |
| `potion_contents` | value | `{"custom_effects":[{"id":"minecraft:haste","amplifier":7,"duration":77,"hidden_effect":{"amplifier":1,"duration":200}}]}` | STK-SHP-042 |
| `dyed_color` | error | `{"rgb":16711680}` | STK-SHP-032 |
| `dyed_color` | error | `[1.0,1.0,1.0,1.0]` | STK-SHP-032 |
| `custom_model_data` | error | `{"floats":["x"]}` | STK-SHP-036 |
| `custom_model_data` | error | `{"colors":["#FF0000"]}` | STK-SHP-036 |
| `block_state` | error | `{"level":1}` | STK-SHP-038 |
| `block_state` | error | `{"level":true}` | STK-SHP-038 |
| `lodestone_tracker` | error | `{"target":{"pos":[0,0,0]}}` | STK-SHP-039 |
| `lodestone_tracker` | error | `{"target":{"dimension":"overworld","pos":[0,0,0]},"tracked":"yes"}` | STK-SHP-039 |
| `trim` | error | `{"material":"minecraft:amethyst","pattern":"minecraft:no_such_pattern"}` | STK-SHP-040 |
| `trim` | error | `{"material":{"palette_id":"mcrs:pal"},"pattern":"minecraft:coast"}` | STK-SHP-040 |
| `trim` | error | `{"material":"minecraft:amethyst"}` | STK-SHP-040 |
| `potion_contents` | error | `"minecraft:no_such_potion"` | STK-SHP-041 |
| `potion_contents` | error | `{"custom_effects":[{"amplifier":1}]}` | STK-SHP-041 |
| `potion_contents` | error | `{"custom_effects":[{"id":"minecraft:speed","duration":"long"}]}` | STK-SHP-041 |
| `potion_contents` | error | `{"custom_name":5}` | STK-SHP-041 |
| `suspicious_stew_effects` | error | `[{"duration":5}]` | STK-SHP-044 |
| `suspicious_stew_effects` | error | `{"id":"minecraft:speed"}` | STK-SHP-044 |
| `instrument` | error | `"minecraft:no_such_horn"` | STK-SHP-046 |
| `instrument` | error | `{"sound_event":"minecraft:entity.item.break","use_duration":1.0,"range":0.0,"description":"x"}` | STK-SHP-046 |
| `instrument` | error | `{"sound_event":"minecraft:entity.item.break","use_duration":-0.0,"range":1.0,"description":"x"}` | STK-SHP-046 |
| `instrument` | error | `{"sound_event":"minecraft:entity.item.break","use_duration":1.0,"range":1.0,"durability_damage":-1,"description":"x"}` | STK-SHP-046 |
| `instrument` | error | `{"sound_event":"minecraft:entity.item.break","use_duration":1.0,"range":1.0}` | STK-SHP-046 |
| `custom_data` | error | `"[1,2]"` | STK-SHP-043 |
| `custom_data` | error | `"{a:"` | STK-SHP-043 |
| `custom_data` | error | `5` | STK-SHP-043 |
| `custom_data` | error | `[]` | STK-SHP-043 |
| `potion_contents` | error | `{"custom_color":[1.0,0.0,0.0]}` | STK-SHP-041 |
| `potion_contents` | decode | `0000010003280001010101c8010001010000` | STK-SHP-042 |

Results:

- The game accepts each case of the kind "value" and rejects each case of the kind "error".
- The colour `[2.0,-0.1,0.5]` gives `-72065`. In `custom_model_data`, the colour `[1.0,0.0,0.0]`
  gives `-65536`. `custom_color` of `potion_contents` rejects the list `[1.0,0.0,0.0]`.
- The position `[33554431,2047,-33554432]` has the wire form `7FFFFFE0000007FF`. The position
  `[0,4096,-1]` keeps `4096` in the saved form, and its wire form is `0000003FFFFFF000`. Thus the
  wire form has `y` = 0.
- The value with `"tracked":true` has no key `tracked` in the saved form.
- The inline trim material with the key `extra` loses that key. The pattern `coast` is written as
  `minecraft:coast`.
- The amplifiers 255, 256, 300 and -1 give `-1`, no key, `44` and `-1` in JSON. On the wire, they
  are `FF 01`, `00`, `2C` and `FF 01`.
- The effect with `"show_particles":false` gets `"show_icon":false` in the saved form.
- The two values of `potion_contents` with `hidden_effect` have no hidden effect in the JSON, the
  NBT and the wire form. The value of `consumable` with the same effect instance keeps
  `hidden_effect`. Its wire form has `01 01 C801 00 01 01 00` for the hidden effect.
- The case of the kind "decode" has a hidden effect on the wire. The JSON of the result has no
  hidden effect. The cache of D8 can give this JSON, so this case does not show what the reader of
  the wire form keeps.
- The durations `-5` and `0` of `suspicious_stew_effects` stay in the saved form.
- `instrument` accepts `use_duration` `0.0` and `range` `3.4028235E38`, and omits
  `durability_damage` `0`. It rejects `range` `0.0`, `use_duration` `-0.0` and
  `durability_damage` `-1`.
- The SNBT case of `custom_data` keeps each tag kind. In the JSON case, `1` and `true` give Byte
  tags, and `1.5` gives a Float tag. `300` gives a Short tag, `3000000000` gives a Long tag, and
  `[1,2]` gives a list of Byte tags.
- The list `[1b,"a",{}]` has the NBT `0A 00000003 | 01 0000 01 00 | 08 0000 0001 61 00 | 00`.
  Its hash is the hash of the list without the wrappers.

**E29.** Rules: STK-SHP-047 to STK-SHP-059.

Steps:

1. Add each case of the table below to the input of the fixture `item_plain` of `tools/fixtures.json`.
2. Write the fixture again with `tools/vanilla-oracle`.
3. For a case of the kind "value", read the JSON, the NBT, the wire form and the hash.
4. For a case of the kind "error", read the rejection.
5. For a case of the kind "decode", give the wire form to the reader. Read the JSON of the result.
6. For a case of the kind "decode error", give the wire form to the reader. Read the decode error.

The fixture keeps the cases of the four kinds in its lists `values`, `errors`, `decodes` and
`decode_errors`. The field `kind` of a case gives the component type.

| Component type | Kind | Input | Rule |
|----------------|------|-------|------|
| `bundle_contents` | value | `["minecraft:arrow",{"id":"minecraft:arrow","count":1,"components":{"minecraft:max_stack_size":64}}]` | STK-SHP-050 |
| `bundle_contents` | value | `[{"id":"minecraft:shulker_box","components":{"minecraft:container":[{"slot":1,"item":{"id":"minecraft:arrow","count":2,"components":{"minecraft:custom_name":"x","!minecraft:max_stack_size":{}}}}]}}]` | STK-SHP-050 |
| `charged_projectiles` | value | `[{"id":"minecraft:firework_rocket","components":{"minecraft:fireworks":{"flight_duration":3,"explosions":[{"shape":"creeper","colors":[255]}]}}}]` | STK-SHP-052 |
| `container` | value | `[{"slot":5,"item":"minecraft:stone"},{"slot":2,"item":{"id":"minecraft:apple","count":3}}]` | STK-SHP-053 |
| `container` | value | `[{"slot":0,"item":"minecraft:stone"},{"slot":0,"item":"minecraft:apple"}]` | STK-SHP-053 |
| `container` | value | `[{"slot":255,"item":"minecraft:stone"}]` | STK-SHP-053 |
| `container_loot` | value | `{"loot_table":"chests/x","seed":1.9}` | STK-SHP-047 |
| `container_loot` | value | `{"loot_table":"minecraft:chests/x","seed":18446744073709551617}` | STK-SHP-047 |
| `container_loot` | value | `{"loot_table":"minecraft:chests/x","seed":-1}` | STK-SHP-055 |
| `bees` | value | `[{"entity_data":"{id:\"bee\",HasNectar:1b}","ticks_in_hive":-1,"min_ticks_in_hive":2400}]` | STK-SHP-049 |
| `bees` | value | a list of 4 occupants `{"entity_data":{"id":"minecraft:bee"},"ticks_in_hive":0,"min_ticks_in_hive":0}` | STK-SHP-056 |
| `firework_explosion` | value | `{"shape":"large_ball","colors":[1.9,-2.9],"fade_colors":[],"has_trail":false}` | STK-SHP-057 |
| `fireworks` | value | `{"flight_duration":255}` | STK-SHP-058 |
| `fireworks` | value | `{"flight_duration":300}` | STK-SHP-058 |
| `fireworks` | value | `{"flight_duration":-1}` | STK-SHP-058 |
| `banner_patterns` | value | 7 layers with the pattern `creeper` and the colours `white`, `orange`, `magenta`, `light_blue`, `yellow`, `lime` and `black` | STK-SHP-059 |
| `bundle_contents` | error | `[{"id":"minecraft:air"}]` | STK-SHP-050 |
| `bundle_contents` | error | `[{"id":"minecraft:stone","count":0}]` | STK-SHP-050 |
| `bundle_contents` | error | `[{"id":"minecraft:stone","count":100}]` | STK-SHP-050 |
| `charged_projectiles` | error | a list of 1025 strings `"minecraft:arrow"` | STK-SHP-052 |
| `container` | error | `[{"slot":256,"item":"minecraft:stone"}]` | STK-SHP-053 |
| `container` | error | `[{"slot":-1,"item":"minecraft:stone"}]` | STK-SHP-053 |
| `container` | error | `[{"item":"minecraft:stone"}]` | STK-SHP-053 |
| `container` | error | a list of 257 maps `{"slot":0,"item":"minecraft:stone"}` | STK-SHP-053 |
| `container` | error | `[{"slot":0,"item":{"id":"minecraft:air"}}]` | STK-SHP-050 |
| `container_loot` | error | `{"seed":1}` | STK-SHP-055 |
| `container_loot` | error | `{"loot_table":"minecraft:chests/x","seed":"1"}` | STK-SHP-047 |
| `container_loot` | error | `{"loot_table":"Not Valid"}` | STK-SHP-055 |
| `bees` | error | `[{"entity_data":{"Health":5.0},"ticks_in_hive":0,"min_ticks_in_hive":0}]` | STK-SHP-049 |
| `bees` | error | `[{"entity_data":{"id":"minecraft:no_such_entity"},"ticks_in_hive":0,"min_ticks_in_hive":0}]` | STK-SHP-049 |
| `bees` | error | `[{"entity_data":{"id":"minecraft:bee"},"ticks_in_hive":0}]` | STK-SHP-056 |
| `bees` | error | `[{"entity_data":{"id":5},"ticks_in_hive":0,"min_ticks_in_hive":0}]` | STK-SHP-049 |
| `firework_explosion` | error | `{"colors":[1]}` | STK-SHP-057 |
| `firework_explosion` | error | `{"shape":"STAR"}` | STK-SHP-057 |
| `firework_explosion` | error | `{"shape":"star","colors":[[1.0,0.0,0.0]]}` | STK-SHP-057 |
| `fireworks` | error | a map with `explosions`: a list of 257 maps `{"shape":"star"}` | STK-SHP-058 |
| `banner_patterns` | error | `[{"pattern":"minecraft:no_such_pattern","color":"red"}]` | STK-SHP-059 |
| `banner_patterns` | error | `[{"pattern":"minecraft:creeper","color":"Red"}]` | STK-SHP-048 |
| `banner_patterns` | error | `[{"pattern":{"asset_id":"mcrs:x"},"color":"red"}]` | STK-SHP-059 |
| `banner_patterns` | error | `[{"pattern":"minecraft:creeper"}]` | STK-SHP-059 |
| `container` | decode | `02 01 8808 01 00 00 00` | STK-SHP-054 |
| `container` | decode | `01 00` | STK-SHP-054 |
| `bees` | decode | `01 67 0A 08 0002 6964 000D 6D696E6563726166743A636F77 00 0A 00` | STK-SHP-049 |
| `container` | decode error | `81 02` | STK-SHP-053 |
| `charged_projectiles` | decode error | `81 08` | STK-SHP-052 |
| `fireworks` | decode error | `00 81 02` | STK-SHP-058 |
| `bees` | decode error | `01 67 00 0A 00` | STK-SHP-049 |
| `bundle_contents` | decode error | `01 00 01 00 00` | STK-SHP-050 |

Results:

- The game accepts each case of the kind "value" and rejects each case of the kind "error".
- The string `"minecraft:arrow"` gives `{"id":"minecraft:arrow"}`. The count 1 is not in the saved
  form. The entry `minecraft:max_stack_size` 64 of an arrow stays in the JSON, the NBT, the wire
  form and the hash.
- The nested `minecraft:container` keeps its removal entry `!minecraft:max_stack_size`. In the
  hash, the value of that key is the empty map.
- Each hash of a value with item templates is the hash of the whole saved tree.
- The slots 5 and 2 give the saved order 2, 5 and 6 elements on the wire. Two maps with the slot 0
  give the item of the later map. The slot 255 gives 256 elements on the wire.
- The seed `1.9` gives 1, and `18446744073709551617` gives 1. The seed `-1` stays in the saved form.
  The table `chests/x` gets the namespace `minecraft`.
- The SNBT entity data gives the entity type `minecraft:bee`. `HasNectar` is a Byte tag in NBT and
  `1` in JSON. The ticks `-1` stay. Four occupants are valid.
- The colours `1.9` and `-2.9` give 1 and -2. The defaults of the explosion are not in the saved
  form.
- The flight durations 255, 300 and -1 give `-1`, `44` and `-1` in JSON. On the wire, they are
  `FF01`, `2C` and `FF01`.
- Seven layers are valid.
- The case `02 01 8808 01 00 00 00` gives the JSON of one slot. The case `01 00` gives `[]`. The
  JSON does not show if the reference keeps the element `00` at the end (D9).
- The case of `minecraft:bees` with the key `id` in the NBT gives the entity type
  `minecraft:pig`, from the VarInt, and no other key.
- Each case of the kind "decode error" gives a decode error: a list that is too long, the end tag
  in place of the compound, and the item air.

**E30.** Rules: STK-SHP-015, STK-SHP-060 and STK-SHP-061.

Steps:

1. Add each case of the table below to the input of the fixture `item_plain` of `tools/fixtures.json`.
2. Write the fixture again with `tools/vanilla-oracle`.
3. For a case of the kind "value", read the JSON, the NBT, the wire form and the hash.
4. For a case of the kind "error", read the rejection.
5. For a case of the kind "decode", give the wire form to the reader. Read the JSON of the result.
6. For a case of the kind "decode error", give the wire form to the reader. Read the decode error.

The fixture keeps the cases of the four kinds in its lists `values`, `errors`, `decodes` and
`decode_errors`. The field `kind` of a case gives the component type.

| Component type | Kind | Input | Rule |
|----------------|------|-------|------|
| `stored_enchantments` | value | `{"sharpness":255}` | STK-SHP-060 |
| `stored_enchantments` | value | `{}` | STK-SHP-060 |
| `painting/variant` | value | `"minecraft:kebab"` | STK-SHP-061 |
| `painting/variant` | value | `"aztec"` | STK-SHP-061 |
| `stored_enchantments` | error | `{"minecraft:sharpness":0}` | STK-SHP-015 |
| `stored_enchantments` | error | `{"minecraft:sharpness":256}` | STK-SHP-015 |
| `stored_enchantments` | error | `{"minecraft:no_such_enchantment":1}` | STK-SHP-015 |
| `stored_enchantments` | error | `{"sharpness":1,"minecraft:sharpness":2}` | STK-SHP-015 |
| `stored_enchantments` | error | `[]` | STK-SHP-015 |
| `painting/variant` | error | `"minecraft:no_such_painting"` | STK-SHP-061 |
| `painting/variant` | error | `{"width":1,"height":1,"asset_id":"mcrs:x"}` | STK-SHP-061 |
| `painting/variant` | error | `5` | STK-SHP-061 |
| `painting/variant` | decode | `01` | STK-SHP-061 |
| `stored_enchantments` | decode | `02 21 01 21 02` | STK-SHP-015 |
| `painting/variant` | decode error | `FF01` | STK-SHP-061 |
| `stored_enchantments` | decode error | `01 FF01 01` | STK-SHP-015 |

Results:

- The game accepts each case of the kind "value" and rejects each case of the kind "error".
- `sharpness` gets the namespace `minecraft`. The level 255 is an Int tag in NBT and `FF01` on the
  wire. The numeric id of `minecraft:sharpness` is `21` on the wire, with no offset.
- The levels 0 and 256 are errors. An enchantment that does not exist is an error. The keys
  `sharpness` and `minecraft:sharpness` in one map give an error for a duplicate key.
- The wire form `02 21 01 21 02` gives the level 2 of the last entry.
- `minecraft:kebab` has the wire form `19`: its numeric id 24 plus 1. `aztec` gets the namespace
  `minecraft`. The saved form and the hash node of each painting variant are a string.
- A map with the fields of a painting variant is an error: the saved form must be a string.
- The wire form `01` gives `minecraft:alban`. `FF01` gives a decode error for the id 254 of
  `minecraft:painting_variant`, and `01 FF01 01` gives a decode error for the id 255 of
  `minecraft:enchantment`. Thus only the painting variant has the offset 1.

**E31.** Rule: STK-SHP-063.

Steps:

1. Write the fixture `potion_colors` of `tools/fixtures.json` with `tools/vanilla-oracle`. The
   oracle makes a value of `minecraft:potion_contents` for each case of the table below.
2. Give each value to the game with the default colour `D` = `-13083194`. Read the colour.

| `potion` | `custom_color` | `custom_effects` (id, amplifier, `show_particles`) | Colour |
|----------|----------------|-----------------------------------------------------|--------|
| no value | no value | none | `FF385DC6` |
| `water` | no value | none | `FF385DC6` |
| `strong_healing` | no value | none | `FFF82423` |
| `turtle_master` | no value | none | `FF8D82E6` |
| `strong_turtle_master` | no value | none | `FF8D85E6` |
| no value | no value | `speed` 0 `true` | `FF33EBFF` |
| no value | no value | `speed` 0 `false` | `FF385DC6` |
| `night_vision` | no value | `speed` 1 `true`; `poison` 0 `false` | `FF62F1CC` |
| no value | no value | `speed` 255 `true`; `poison` 0 `true` | `FF33EAFE` |
| no value | no value | `instant_health` 2 `true`; `wither` 1 `true` | `FFC23C37` |
| `strong_healing` | `65280` | `speed` 0 `true` | `0000FF00` |
| no value | `0` | none | `00000000` |

Results:

- `custom_color` gives the colour as it is, with its alpha. The effects then have no effect.
- A potion with no effect instance gives `D`. An effect instance with `show_particles` `false`
  gives no part of the colour.
- The amplifier gives the weight of an effect instance. `turtle_master` and
  `strong_turtle_master` have different amplifiers and thus different colours.
- The effect instances of `potion` and of `custom_effects` mix into one colour.
- A colour from the effects has the alpha 255.

**E32.** Rules: STK-SHP-065 to STK-SHP-068.

Steps:

1. Run `python3 -I tools/item-component-samples/record.py` with `MINECRAFT_EULA=true`. The script
   does steps 2 to 5 of this experiment, steps 1 to 3 of E33 and the steps of E37 to E39 in one
   run. It writes both fixtures and puts no byte of its own into them. A new snapshot needs no
   other step.
2. Give the cases of `tools/item-component-samples/cases.json` to `tools/vanilla-oracle`, with the
   golden `item_plain`.
3. For a case of the kind "value", read the JSON, the NBT, the wire form and the hash.
4. For a case of the kind "error", read the rejection.
5. Put each value into `docs/spec/fixtures/item-component-samples.json` under the key of its
   component type, in the order of the component types of `item-component-shapes.json`. Put a
   value of `minecraft:can_break` that holds only one predicate under the key of its predicate
   type.

The cases add these values to one sample of each component type:

| Component type | Input | Rule |
|----------------|-------|------|
| `attribute_modifiers` | one modifier with no `display` | STK-SHP-016 |
| `profile` | `"Notch"` | STK-SHP-024 |
| `profile` | a full profile with the property names `a`, `b` and `c` | STK-SHP-025, STK-SHP-066 |
| `profile` | `{"name":"Alex","properties":{"textures":["v1","v2"]}}` | STK-SHP-025 |
| `can_break` | `{"blocks":"minecraft:oak_log","state":{"axis":"y"}}` | STK-SHP-067 |
| `can_place_on` | `[{"blocks":"minecraft:stone"}]` | STK-SHP-067 |
| `dispense_behavior` | a registry key, then a list of two behaviours, then the empty list | STK-SHP-084 |
| `potion_contents` | `"minecraft:swiftness"` | STK-SHP-041 |
| `dyed_color` | `16711680` | STK-SHP-035 |
| `lock` | `{"count":{"min":2,"max":10},"predicates":{"minecraft:container":{"items":{"size":0}}}}` | STK-SHP-068 |
| `can_break` | one value for each of the 15 predicate types, in `predicates` | STK-SHP-067, STK-SHP-068 |

Results:

- The game accepts each value.
- `"Notch"` gives `{"name":"Notch"}` and a partial profile on the wire. The full profile has the
  first byte `01`. The map form of the properties gives the list form.
- A list of one block predicate gives one block predicate in the saved form.
- `"minecraft:swiftness"` gives `{"potion":"minecraft:swiftness"}`.
- Bounds with two different limits stay a map. Bounds with equal limits give one number.
- On the wire, the key of each predicate type has the byte `01` and its protocol id. The value is
  one network NBT of the saved form.

**E33.** Rule: STK-SHP-005.

The script of step 1 of E32 does these steps.

Steps:

1. Give the cases of `tools/item-component-samples/wire-reads.json` to `tools/vanilla-oracle`, with
   the golden `item_plain`.
2. Give each wire form of the kind "decode" to the reader. Read the JSON of the result.
3. Put the results into `docs/spec/fixtures/item-component-wire-reads.json`.

Each case has the id -1 or an id that is not in its list. For a list without gaps, that id is
one larger than the largest id. The rabbit list has the id 6, in the gap below the id 99. The
tropical fish pattern has the id 2, which is not a packed id of a pattern. The horse list has one
more case with the id 8. The cases cover these lists:

- the rarity, the dye colour, the swing type and the use animation;
- the variants of llama, horse, parrot, mooshroom, fox, axolotl and rabbit;
- the salmon size and the tropical fish pattern;
- the firework shape, the equipment slot, the operation, the slot group and the display type.

Results:

- The llama, parrot, salmon and mooshroom lists give the largest id for the larger id, and the id 0
  for -1.
- The horse list gives the id 0 for the id 7, the id 1 for the id 8, and the id 6 for -1.
- Each other list gives the name with the id 0 for each case. For the rabbit and the tropical fish
  pattern, that name is also the default name of the list.
- No case of a list of names gives a decode error.

**E34.** Rule: STK-SHP-069.

Steps:

1. Give the case of the kind "error" of `tools/item-component-samples/cases.json` to
   `tools/vanilla-oracle`. The case is a map with the four fields of a jukebox song.
2. Make the wire form of an inline song: `00`, then the inline sound event
   `00 0B 6D6372733A637573746F6D 01 41480000`, then the network NBT of the text
   `{"translate":"item.minecraft.stone"}`, then `41200000`, then `05`.
3. Give that wire form to the reader of `minecraft:jukebox_playable` as a case of the kind
   "decode error".

Results:

- The reader of the saved form refuses the map: the saved form must be a string.
- The reader of the wire form reads the inline song. The oracle reports that the case decodes.

**E35.** Rules: STK-SHP-034, STK-SHP-065, STK-SHP-070, STK-SHP-071 and STK-SHP-072.

Steps:

1. Give the cases of `tools/item-component-samples/follow-ups.json` to `tools/vanilla-oracle`, with
   the golden `item_plain`.
2. Do step 1 two times, each time in a new run of the game.
3. For each case of the kind "value", compare the wire forms of the two runs. Compare the wire form
   of each input with the wire form of the same entries in the reverse order.
4. For each case of the kind "decode", read the saved form in JSON.
5. Give the wire form `AC02 00` of `minecraft:fireworks` to the reader as one case of the kind
   "decode", in a file of its own.

The cases cover these values:

| Component type | Cases | Rule |
|----------------|-------|------|
| `enchantments` | 8 enchantments, in one order and in the reverse order | STK-SHP-070 |
| `block_state` | 4 properties, in one order and in the reverse order | STK-SHP-070 |
| `can_break` | a block predicate with 4 properties in `state`, in two orders | STK-SHP-070 |
| `can_place_on`, `lock` | 4 entries in `components` and 3 entries in `predicates`, in two orders | STK-SHP-070 |
| `use_remainder` | a stack with 4 set entries and 1 removed entry, in two orders | STK-SHP-070 |
| each of these types | the field `json` of each sample, as the input | STK-SHP-070 |
| `sign_text_front` | no filtered lines, filtered lines equal to `messages`, and different filtered lines, as values and as wire forms | STK-SHP-071 |
| `writable_book_content`, `written_book_content` | bare pages, map pages, a text page that is a map, and a map without `raw` | STK-SHP-072 |
| `potion_contents` | an effect instance with the amplifier `300`, `-1`, `256` and `255` on the wire | STK-SHP-034 |

Results:

- `block_state`, the `state` of a block predicate, `components` and `predicates` of a block
  predicate, and the patch of a stack have the order of the JSON input on the wire. The two runs
  give the same bytes.
- The order of the enchantments on the wire is different in the two runs, also for one input.
- `lock` gives one wire form for the two orders of its input.
- The saved form in JSON of the sign text omits `filtered_messages` when the filtered lines are
  equal to `messages`, and the wire form has `00`. The wire form with `01` and equal lines gives
  the same saved form.
- The two books accept a bare page and give the map. The text page `{"text":"x","bold":true}` is
  the raw value of its page. A map with only `filtered` is an error for a page and for a title.
- The amplifier `300` and `256` give 255, and the saved form in JSON is `-1`. The amplifier `-1`
  gives 0.
- The decode of `AC02 00` of `minecraft:fireworks` succeeds, with the flight duration 300. Then the
  writer of the saved form refuses the value, so the oracle stops. This agrees with deviation D10.
  Thus `tools/item-component-samples/follow-ups.json` does not hold this case.

**E36.** Rule: STK-SHP-065.

Steps:

1. Give `tools/item-component-samples/registry-ids.json` to `tools/vanilla-oracle`, with the
   golden `item_nested`. The file names each entry of 22 data-pack registries.
2. Read the numeric id of each entry from the output.
3. Compare each id with the index of the entry in the list of its registry in
   `assets/mcrs/reports/names.json`.

Results:

- The 324 entries of the 22 registries have the id that is equal to their index in
  `assets/mcrs/reports/names.json`.

**E37.** Rules: STK-SHP-001 and STK-SHP-065.

Steps:

1. Give `tools/item-component-samples/defaults.json` to `tools/vanilla-oracle`, with the golden
   `item_plain`. Each case holds one or more fields with a default at that default, as an absent
   key.
2. Read the JSON, the NBT, the wire form and the hash of each value.
3. Put each value into `docs/spec/fixtures/item-component-samples.json`, as E32 does.

The cases cover these fields:

| Component type | Fields at their default |
|----------------|-------------------------|
| `use_effects`, `custom_model_data`, `tooltip_display`, `weapon`, `attack_range`, `death_protection`, `blocks_attacks`, `piercing_weapon`, `kinetic_weapon`, `writable_book_content`, `lodestone_tracker`, `fireworks` | each field with a default, with the input `{}` |
| `attack_animation` | `type` and `duration` |
| `food` | `can_always_eat` |
| `consumable` | each field with a default; then `duration` of an effect instance, and `diameter` and `directional_particles` of `minecraft:teleport_randomly` |
| `tool` | each field with a default |
| `equippable` | each field with a default |
| `written_book_content` | `generation`, `pages` and `resolved` |
| `trim` | `decal` of an inline pattern |
| `instrument` | `durability_damage` of an inline instrument |
| `fireworks` | `colors` of an explosion |
| `profile` | `properties` of a full profile |
| `container_loot` | `seed` |
| `can_break` | `amount` of an attribute modifier predicate, `amplifier` of an effect predicate, and `flight_duration` and `generation` of the predicates `minecraft:fireworks` and `minecraft:written_book_content` |

Results:

- The saved form in JSON of each value has no key for a field at its default, except a field with
  `write: always`.
- `decal` of the inline trim pattern is `false` in the saved form. `show_icon` of the effect
  instance is `true`, equal to `show_particles`.
- With the samples of E32 and E38, each of the 100 fields with a default in the shape file has
  a sample at its default.

**E38.** Rules: STK-SAV-009, STK-SHP-034 and STK-SHP-065.

Steps:

1. Give the field `decodes` of `tools/item-component-samples/read-samples.json` to
   `tools/vanilla-oracle`, with the golden `item_plain`. Read the JSON of each value.
2. Give that JSON as the field `values` of the same file. Read the NBT, the wire form and the hash.
3. Put each value into `docs/spec/fixtures/item-component-samples.json` with the key
   `wire_source` and the value `read`. Its field `wire` is the wire form of step 1.
4. Do not record the hash of the stack with the entry of `minecraft:creative_slot_lock`. The
   component has no hash (STK-HSH-008).

The cases:

| Component type | Wire form | Rule |
|----------------|-----------|------|
| `potion_contents` | an effect instance with the amplifier `300` | STK-SHP-034 |
| `potion_contents` | an effect instance with the amplifier `-1` | STK-SHP-034 |
| `use_remainder` | a stack with 4 value entries, 1 removal entry and a value entry of `minecraft:creative_slot_lock` | STK-SAV-009 |

Results:

- The amplifier `300` gives 255, and the saved form in JSON is `-1`. The amplifier `-1` gives 0,
  and the saved form has no key `amplifier`.
- The stack decodes. Its saved form has the 4 value entries and the removal entry, and no key for
  `minecraft:creative_slot_lock`. The game reports no error.

**E39.** Rules: STK-SHP-073, STK-SHP-074, STK-SHP-075, STK-SHP-005 and D17.

Steps:

1. Give the fields `values`, `errors` and `decode_errors` of
   `tools/item-component-samples/limits.json` to `tools/vanilla-oracle`, with the golden
   `item_plain`.
2. For a case of the kind "value", read the JSON, the NBT, the wire form and the hash.
3. For a case of the kind "error", read the rejection.
4. For a case of the kind "decode error", read the decode error.
5. Give each case of the field `no_wire_form` of the same file as the only case of the field
   `values`. Read the error that stops the run.
6. Put the value into `samples` of `docs/spec/fixtures/item-component-samples.json`.
7. Put each case of the kind "error" into `refused` of the same file, and each case of step 5 into
   `no_wire_form`.
8. Put each case of the kind "decode error" into
   `docs/spec/fixtures/item-component-wire-reads.json`.

The 65 entries of `predicates` in the cases are the first 65 saved types by type id that are not
predicate types. Each entry has the value `{}`.

The cases:

| Shape | Component type | Kind | Input | Rule |
|-------|----------------|------|-------|------|
| `list` | `lore` | decode error | the number 257: `81 02` | STK-SHP-073 |
| `list` | `lore` | error | 257 lines | STK-SHP-073 |
| `slots` | `container` | decode error | the number 257: `81 02` | STK-SHP-073 |
| `slots` | `container` | error | 257 slots with the slot numbers 0 to 256 | STK-SHP-073 |
| `multimap` | `profile` | decode error | a partial profile with the number of properties 17 | STK-SHP-073 |
| `multimap` | `profile` | error | the list form with 17 properties | STK-SHP-073 |
| `keyed_map` | `can_break` | decode error | one block predicate with the number of `predicates` 65 | STK-SHP-073 |
| `keyed_map` | `can_break` | no wire form | one block predicate with 65 entries of `predicates` | STK-SHP-078 |
| `keyed_map` | `lock` | value | 65 entries of `predicates` | STK-SHP-073 |
| `string` | `written_book_content` | decode error | a `title` of 33 code units | STK-SHP-073 |
| `string` | `written_book_content` | error | a `title` of 33 code units | STK-SHP-073 |
| `string` | `written_book_content` | no wire form | an `author` of 32768 code units | STK-SHP-078 |
| `string` | `can_place_on` | no wire form | a value of `state` of 32768 code units | STK-SHP-078 |
| `string` | `item_model` | no wire form | 32758 code units `a`, without a namespace | STK-SHP-074 |
| `string` | `map_decorations` | no wire form | a key of 21846 code units `U+30A2` | STK-SHP-075 |

Results:

- Each case of the kind "decode error" is a decode error. For a number of elements, the error
  occurs at the number. For the title, the error states 33 code units and the limit 32.
- Each case of the kind "error" is an error of the reader of the saved form. The error states the
  number of elements or of code units and the limit. For the container, the error is the number of
  elements and not a slot number.
- The game reads each saved form of step 5. Its writer of the wire form then gives an error for
  the number above the limit. For `item_model`, the error states 32768 code units and the limit
  32767. The same input with 32757 code units gives a value.
- For `map_decorations`, the writer of the saved form in NBT gives the error first. The error
  states 65538 bytes.
- The game accepts the lock with 65 entries of `predicates` in each format. Its wire form is one
  network NBT.

**E40.** Rules: STK-SHP-076 and D17.

Steps:

1. Give the fields `decodes` and `decode_errors` of `tools/item-component-samples/quota.json` to
   `tools/vanilla-oracle`, with the golden `item_plain`. Each case is a wire form of
   `minecraft:custom_data`.
2. For the case of `decodes`, read the value.
3. For the case of `decode_errors`, read the decode error.

The cases:

| Kind | Wire form | Charge |
|------|-----------|--------|
| decode | a Compound tag with one entry: a name of 26 code units `a`, and a List tag of 40326 empty Compound tags | 2097152 |
| decode error | the same with a name of 27 code units `a` | 2097154 |

Results:

- The game reads the first case. Its value is a map with 40326 empty maps in the list.
- The second case is a decode error. The error states the quota 2097152 and a total of 2097118
  before the last charge of 36. That charge is the charge of the entry, after the value.

**E41.** Rules: STK-TPL-009 and STK-TPL-011.

Steps:

1. Run the task `dumpGolden` of `tools/vanilla-oracle` with `-Pgolden=nbt_depth` and
   `-PgoldenIn=docs/spec/fixtures/nbt-depth.json`. Copy the output file back to that path. A case
   gives the number of Compound tags in the chain and the inner tag.
2. Write the chain of each case as a network NBT. Read it with the reader of a network NBT.
3. Write the chain as a saved NBT file. Read it with the reader that keeps each tag.
4. Read the same file with the reader that skips each field of the root.
5. For each read, record if the reader accepts the tree or refuses it.

The oracle stops when a read takes less than the whole input, or when a refusal does not state the
depth limit of 512.

Results:

- The three reads give the same result for each case.
- Each case with a deepest level of 512 is accepted. Each case with a deepest level of 513 is
  refused. The error states the depth limit 512.
- A List of each fixed-size kind has one level. An empty List has one level, also with the element
  kind End.
- A Byte array in the Compound tag at the level 512 is accepted.

**E42.** Rules: STK-SHP-077, STK-SHP-049 and D18.

Steps:

1. Give the field `values` of `tools/item-component-samples/unknown-names.json` to
   `tools/vanilla-oracle`, with the golden `item_plain`. Each case of `values` is a control: a valid
   value with a tag or an entry that exists.
2. Read the wire form of each control.
3. Make each case of `errors` from the saved form of one control. Change the namespace of one tag
   or of one entry from `minecraft` to `mcrs_none`.
4. For a registry without a tag in the vanilla data pack, change the entry of the control into a
   tag with the namespace `mcrs_none`. These registries are `attribute`, `jukebox_song`,
   `mob_effect`, `trim_material`, `trim_pattern` and `villager_type`.
5. Make each case of `decode_errors` and `decodes` from the wire form of one control. Change the
   name of the tag as in steps 3 and 4, or change the numeric id. The other bytes stay.
6. Give the file with its four fields to `tools/vanilla-oracle`. Read the error of each case of
   `errors` and of `decode_errors`, and the value of each case of `decodes`.
7. Put the output into `docs/spec/fixtures/item-unknown-names.json`. In each error, write a
   registry as its identifier.

The cases of `errors` are saved forms in JSON. A case of `decode_errors` for a component type of the
kind "network NBT" of STK-SHP-077, and for a predicate type, is a network NBT. A numeric id that
names nothing is the VarInt `7F` for a registry with fewer than 126 entries. For `item`, `block`,
`entity_type` and `sound_event`, it is the VarInt `FF 7F`. In an `entry_or_inline` place, the
VarInt is the id plus 1, thus the id is 126 or 16382. In each other place, the id is 127 or 16383.
For entity data, one more case has the id -1.

The cases cover each pair of a registry and a kind of STK-SHP-077 with these component types:

| Component type | Names that name nothing |
|----------------|-------------------------|
| `minecraft:lock` | a tag of `potion`, `attribute`, `enchantment`, `jukebox_song`, `trim_material`, `trim_pattern` and `villager_type` in a predicate type; a tag of `item` in `items`; an entry as a key of `components` and of `predicates` |
| `minecraft:can_break` | an id as a key of `components`, and of `predicates` in each of its two forms |
| `minecraft:tool`, `minecraft:equippable`, `minecraft:repairable` | a tag, and an entry in a list |
| `minecraft:damage_resistant`, `minecraft:provides_banner_patterns` | a tag |
| `minecraft:death_protection` | a tag of `mob_effect`; an entry of `consume_effect_type` |
| `minecraft:trim` | an entry of `trim_material`, and an entry of `trim_pattern` |
| `minecraft:instrument` | an entry of `instrument`; an entry of `sound_event` in an inline instrument |
| `minecraft:entity_data`, `minecraft:bees`, `minecraft:block_entity_data` | an entity type or a block entity type |
| each other component type of the table of STK-SHP-077 | an entry |

Results:

- Each case of `errors` is an error. For a tag, the error states the tag and the registry.
- Each case of `decode_errors` is a decode error. For a tag in a wire form that is not a network
  NBT, the error is `No value present`. For a numeric id, the error states the id.
- Each case of `decodes` gives the entity type `minecraft:pig`. These are the ids 16383 and -1 of
  `minecraft:entity_data`, and the id 16383 of an occupant of `minecraft:bees`.
- The game reads each control. The controls with a tag keep the name of the tag on the wire.

**E43.** Rules: STK-SHP-065 and STK-SHP-078.

Steps:

1. Run `python3 -I tools/vanilla-server/experiments/predicate-roots/make_pack.py <root> <folder>`.
   `<root>` is the root of the repository. The script writes the data pack `predicate-roots` with
   one predicate file for each case of the table below.
2. Start the vanilla server of `tools/vanilla-server` with the EULA accepted.
3. Copy the data pack with only the file `control` into the folder `datapacks` of the world.
4. Send `reload` to the console. Then send `execute if predicate mcrs:control`.
5. For each case, add its file to the data pack, and do step 4 again with the name of the case.
   Remove the file of a case that the server refuses.

The 65 keys of `predicates` in the cases are the keys of the case `lock` of experiment E39. Each
key has the value `{}`. The 65 entries of `components` are the first 65 saved types by type id that
have a sample in `docs/spec/fixtures/item-component-samples.json` and that are not predicate types.
Each entry has the field `json` of the first sample of its type. The script skips a sample with
`saved_source` `nbt` and a sample with `wire_source` `read`.

| Case | Predicate file | Rule |
|------|----------------|------|
| `control` | `location_check` with the block predicate `{"blocks": "minecraft:stone"}` | none |
| `entity_predicates_65` | `entity_properties` with 65 entries of `predicates` | STK-SHP-078 |
| `entity_components_65` | `entity_properties` with 65 entries of `components` | STK-SHP-078 |
| `location_block_65` | `location_check` with a block predicate with 65 entries of `predicates` | STK-SHP-078 |
| `match_block_65` | `match_block` with 65 entries of `predicates` | STK-SHP-078 |
| `location_block_long_state` | `location_check` with a block predicate whose `state` has the value `facing` of 32768 code units | STK-SHP-078 |
| `entity_predicates_bad_key` | `entity_properties` with the key `minecraft:zzz` in `predicates` | STK-SHP-065 |
| `location_block_list` | `location_check` with a list of one block predicate in `block` | STK-SHP-065 |

Results:

- The server loads the control. `execute if predicate mcrs:control` gives `Test failed`. A name
  that the server did not load gives an error that the element is not in the registry
  `minecraft:predicate`.
- The server loads each case of the rows 2 to 6. `execute if predicate` gives `Test failed` for
  each of them.
- The server refuses the reload for `entity_predicates_bad_key`. The error states that `minecraft:zzz`
  is a key of neither `minecraft:data_component_predicate_type` nor
  `minecraft:data_component_type`.
- The server refuses the reload for `location_block_list`. The error states that the value is not a
  JSON object.
- A refused file stops the whole reload, and the server keeps its old data.

**E44.** Rules: STK-SHP-005, STK-SHP-079, STK-SHP-080 and STK-SHP-081.

Steps:

1. Give the cases of `tools/item-component-samples/settled-reads.json` to `tools/vanilla-oracle`,
   with the golden `item_plain`.
2. For a case of the kind "value", read the JSON and the NBT.
3. For a case of the kind "error", read the rejection.
4. For a case of the kind "decode", give the wire form to the reader. Read the JSON of the result.
5. For a case of the kind "decode error", give the wire form to the reader. Read the decode error.
6. Give each case of `tools/item-component-samples/out-of-range-writes.json` alone to the same
   tool, because the tool stops at the first error.
7. For each case of step 6, give the wire form to the reader. Write the value as JSON.

The cases:

- `attack_animation` and `interact_animation`: the values `{"type":null}`, `{"duration":null}`,
  `{"type":null,"duration":null}`, `{"type":"stab","duration":null}` and `{"type":null,"duration":3}`.
- `enchantable`: the error `{"value":null}`, and the decode errors `00` and `FFFFFFFF0F`.
- 15 decodes of an id out of a list of names, with the id in decimal: `rarity` 7;
  `map_post_processing` 2 and -1; `dye` 16 and -1; `fox/variant` -3; `salmon/size` 5;
  `parrot/variant` 9 and -2; `tropical_fish/pattern` 3 and 1282; `rabbit/variant` 100;
  `horse/variant` 13 and -8; the swing type 5 of `attack_animation`.
- The cases of E26, E29 and E30 for `profile` with the key `unknown`, `profile` with the map form of
  the properties, `bees` with the entity data as SNBT, and `stored_enchantments` with `sharpness`
  and `minecraft:sharpness`. Also `enchantment_glint_override` with the JSON number `1`.
- Step 6: `minimum_attack_charge` with the wire forms `80000000` (`-0.0`), `3FC00000` (`1.5`) and
  `7FC00000` (a NaN); `potion_duration_scale` with `BF800000` (`-1.0`).

Results:

- A field with `null` gives the value without that field. `{"type":"stab","duration":null}` gives
  `{"type":"stab"}`. `{"value":null}` of `enchantable` is an error for a missing key `value`.
- The two wire forms of `enchantable` give a decode error for a value that is not positive.
- Each of the 15 decodes gives a name, as deviation D16 states. No decode gives an error.
- The cases of E26, E29 and E30 give the results of those experiments again. The JSON number `1` of
  `enchantment_glint_override` is an error.
- The reader accepts each wire form of step 6. The writer of JSON then gives an error for the range
  of the component type.

**E45.** Rules: STK-HSH-009, STK-SHP-082 and STK-SHP-083.

Steps:

1. Give the cases of `tools/item-component-samples/repeated-keys-and-zero.json` to
   `tools/vanilla-oracle`, with the golden `item_plain`.
2. For a case of the kind "value", read the JSON, the NBT, the hash and the wire form.
3. For a case of the kind "decode", give the wire form to the reader. Read the JSON of the result.

The cases:

- `enchantments` with the key `sharpness` two times, and with an earlier level 0.
- `attack_animation` with the key `duration` two times, and with an earlier value -1.
- `profile` with the map form of the properties `{"x":["1"],"y":["3"],"x":["2"]}`.
- `break_sound` with `range` `-0.0` and `0.0`; `blocks_attacks` with `base` `-0.0` in
  `item_damage`, and `{}`; `tool` with `default_mining_speed` `-0.0` and `0.0`.
- The decode of `tool` with `default_mining_speed` as `80000000`.
- The decodes of `custom_data` with a Float tag and a Double tag with the bytes of `-0.0`.

Results:

- The last occurrence of a key gives the value. An earlier value that is not valid gives no error.
  The properties give `x` with the value `2`, then `y`.
- The JSON and the wire form keep `-0.0`. The NBT has `0.0f` in place of `-0.0`. `blocks_attacks`
  writes `base` in NBT, as `0.0f`.
- The hash of each value with `-0.0` is different from the hash of the value with `0.0`.
- The decode of `tool` gives `-0.0`. The two decodes of `custom_data` give `0.0`.

**E46.** Rules: STK-SHP-002, STK-SHP-043, STK-SHP-047, STK-SHP-065, STK-SHP-072, STK-SHP-080,
STK-TPL-002 and D13.

Steps:

1. Run `python3 tools/item-component-samples/book_and_numbers.py <file>`. The script writes the
   cases into the file. Give that file to `tools/vanilla-oracle`, with the golden `item_plain`.
2. For a case of the kind "value", read the JSON, the NBT, the hash and the wire form.
3. For a case of the kind "error", read the rejection.
4. For a case of the kind "decode", give the wire form to the reader. Read the JSON of the result.
5. For a case of the kind "decode error", give the wire form to the reader. Read the decode error.

The cases:

- `container_loot` with the seeds `1e19`, `1.0e19`, `10000000000000000000`, `1.5e19`, `9.3e18`,
  `-1e19` and `1e400`.
- `map_id` with `3000000000`, `3000000000.5`, `1e10`, `-3e9` and `1e400`.
- `written_book_content` with one page of: 32765 and 32766 `a`; the map `{"text":...}` of 32765
  `a`; 16382 and 16383 `"`; 16382 U+000A; 5460 and 5461 U+0001; 5461 U+2028; 5461 U+2029; 16383 characters
  outside the Basic Multilingual Plane; 32765 `<`, U+007F and `é`; `{"raw":"x","filtered":...}`
  with 32766 `a`.
- `use_remainder` with `{"id":"minecraft:stone","extra":1}`; `pot_decorations` with
  `{"back":"minecraft:brick","extra":1}`.
- `bucket_entity_data` with `"{a:1}"`, `"[1,2]"` and `1`.
- The decodes of `enchantment_glint_override` `02` and `FF`.
- The decodes of `written_book_content` with the generations 3, 4 and -1. Also the byte `02` for
  `resolved` and for the filtered title, and a page of 32766 `a`.

Results:

- The seeds give -8446744073709551616 three times, -3446744073709551616, -9146744073709551616,
  8446744073709551616 and 0. The value with the seed 0 has no key `seed`.
- The map ids give -1294967296 two times, 1410065408, 1294967296 and 0.
- Each page of 32767 code units or less is valid. Each page above 32767 code units is an error for
  the size of the component, also the filtered page. Thus `<` and U+007F have no escape, and `é`
  counts as 1 code unit. The pages of 5461 U+2028 and of 5461 U+2029 are errors. Thus each of
  the two characters counts as 6 code units, the length of its escape (REG-FLD-561).
- The key `extra` is absent from the JSON of the two values.
- `"{a:1}"` gives the compound `{a:1}`. `"[1,2]"` and `1` are errors.
- `02` and `FF` give `true`. The byte `02` gives `resolved` `true`, and a filtered title.
- The generation 3 gives a value. The generations 4 and -1 give a decode error for the range.
- The page of 32766 `a` gives a value, and the writer of JSON writes that page.

**E47.** Rules: STK-SHP-065 and STK-SHP-086.

Steps:

1. Run `python3 tools/vanilla-oracle/absent-fields/measure.py <directory>`. The script uses 1.21.4,
   1.21.5, 1.21.6, 1.21.8, 1.21.10, 1.21.11, 26.1.2, 26.2, 26.3 and 26.4.
2. For each place that holds a map, the script writes one value with each field. It then removes one
   field at a time. Each release reads each value as the saved form in NBT.
3. Compare each value with an absent field to the value with the field at its default. The two
   values, their NBT and their wire forms must be equal.
4. Read `held.txt` of the directory. It gives the held value of each field with `none`. When its
   text does not name the field, compare the NBT of the two values in `out-<release>.jsonl`.
5. Give each release `{}` as the value of `minecraft:rarity`.

Results:

- The script writes the fixture. It stops when an absent field gives a value that no entry explains.
- No field with `none` holds a value, in the text or in the NBT.
- `{}` of `minecraft:rarity` is an error in each release.

**E48.** Rules: STK-SHP-002, STK-SHP-034 and STK-SHP-087.

1. Run the task `dumpGolden` of `tools/vanilla-oracle` with the golden `text_nbt` and the input
   `docs/spec/fixtures/item-saved-numbers.json`. Each case is a text with a `show_item` hover event.
   The event holds an item template with one number.
2. The codec of the game reads the NBT of each text. The output replaces the input file.

Results:

- Each count out of `1..99` after the conversion to 32 bits is an error, and the text has no value.
- `minecraft:max_stack_size`, the level of an enchantment and `minecraft:ominous_bottle_amplifier`
  give the same kind of error.
- The amplifier and `flight_duration` give the low 8 bits: 300 gives `44b`, and 256 gives 0. The
  writer omits the value 0.

**E49.** Rules: STK-EQ-006, STK-SHP-075 and D17.

Start the server with the scripts of `tools/vanilla-server/experiments/`. Each stack is a stick in slot 0 of a
chest.

1. Put sticks with `custom_data={v:-0.0d,f:-0.0f}`, `custom_data={v:0.0d,f:0.0f}` and
   `custom_model_data={floats:[-0.0f]}` into chests with `item replace`. Compare each with the other zero with
   `execute if items block`.
2. Put a stick with a `custom_name` of 70000 letters `x` into a chest. Put a stick with a `can_break`
   into a second chest. Its predicate `minecraft:custom_data` has three strings of 30000 letters `x`.
3. Join with `bot.py`. Copy a stick of step 2 to the hotbar with `item replace entity … from block`.
4. Stop the server and read the column. Write the bytes of `-0.0` into the `custom_data` of a stick.
   Write the `can_break` of step 2 into a chest, with the predicate as a compound.
5. Start the server. Repeat the compare of step 1 for the changed stick. Read each chest with
   `data get block`. Repeat step 3 for the changed chest.

Results:

- Each compare of the two zeros passes, also after the read of the bytes `-0.0`.
- The commands of step 2 succeed, and `data get block` shows the full values.
- In step 3, the server logs an encode error for the packet of the slot: 70000 bytes for the name and 90016
  bytes for the predicate. The player gets a disconnect with `disconnect.genericReason`. With three
  strings of 10 letters, the player stays.
- The column has the empty string for the name and for the predicate. After the load, the name is empty
  and `can_break` has no predicate.
- The chest of step 4 loads with the full predicate. Its stick also closes the connection, and the next
  save has the empty string.
