# Item models of the client: behavioural specification

An item model file of the client resource pack tells how the client draws a stack. A condition
model in that file selects one of two item models with a test on the stack. This document states
the test `minecraft:component`. It tests the data components of the stack with one data
component predicate.

## 0. Conventions

### 0.1 Terms

- **Identifier**, **registry**, **tag**, **static registry**, **data-pack registry**: as
  `registry.md`, section 0.1, defines them.
- **Stack**, **empty stack**, **effective component**: as `item-stack.md` defines them
  (STK-EMP-001, STK-PAT-002).
- **Resource set**, **content error**, **missing model**: as `block-model-resolution.md`,
  section 0.1, defines them.
- **Item model file**: the file `assets/<ns>/items/<path>.json` of the resource set. It is the
  item model file of the identifier `<ns>:<path>`. Its field `model` holds one item model.
- **Item model**: a JSON object with the field `type`. The type selects the other fields.
- **Condition model**: an item model of the type `minecraft:condition`. It has the field
  `property`, the fields of that property, and the item models `on_true` and `on_false`. It
  draws `on_true` when the property is true for the stack. Else it draws `on_false`.
- **Component condition**: a condition model with the property `minecraft:component`.
- **Data component predicate**, **predicate type**: as `registry-fields.md` (REG-FLD-597) and
  `predicates.md`, section 3.3, define them.
- **Pass**, **fail**: as `predicates.md`, section 0.1, defines them.
- **World**: the world that the client is in. Its registries are the entries of the registry
  data packets. Its tags are the tags of the update tags packets (`registry.md`).
- **Reference**: an identifier or a tag in the field `value` that names entries of a registry.
- **Missing item model**: the item model that the client draws for an identifier with no
  loaded item model file. It draws the missing model (BMR-MODEL-007).

### 0.2 Provenance and kind

The labels of `registry.md`, section 0.3, apply. The kinds of rule are those of `README.md`,
section "Semantics, not accidents".

### 0.3 Artefacts cited

- `docs/spec/fixtures/item-model-component.json`: the results of experiment IMD-TEST-001. The
  task `dumpItemModelComponent` of `tools/vanilla-oracle` writes it to the directory of the
  property `oracleOut`. It lists the stacks of the experiment. For each component condition, it
  gives the result of the load, the result of the resolution against the world, the stacks for
  which the condition is true and the stacks for which the test stops with an error.

### 0.4 ID prefixes

| Prefix | Subject |
|--------|---------|
| `IMD-COND` | the component condition |
| `IMD-TEST` | experiments |
| `IMD-DEV` | intentional deviations |

### 0.5 Scope

This document covers the component condition. The other item model types, the other properties
of a condition model, the tint sources and the draw of an item model are not in its scope.

---

## 1. The component condition

### IMD-COND-001: Fields

- **Inputs:** a component condition in an item model file.
- **Behavior:**
  1. The field `predicate` is an identifier. The client first looks up the identifier in the
     registry `minecraft:data_component_predicate_type`. When that lookup fails, it looks up the
     identifier in the registry `minecraft:data_component_type`.
  2. The field `value` is the value of the predicate type, in the form of the rule "data
     component predicate `<id>`" of `registry-fields.md`.
  3. When `predicate` names a component type, `value` must be a JSON object. The fields of
     that object have no effect.
  4. Both fields are necessary. Neither field has a default value.
- **Postconditions:** an identifier that names both a predicate type and a component type
  selects the predicate type. For example, `"predicate": "minecraft:custom_data", "value": {}`
  is the predicate type `custom_data` with an empty NBT predicate. That predicate passes also
  for a stack without the component `minecraft:custom_data` (PRED-ITM-014).

Provenance: `source_suggested_black_box_confirmed` (the artefact of IMD-TEST-001: the
conditions `custom_data_empty`, `dyed_color_any`, `dyed_color_any_extra`, `error_no_value`,
`error_no_predicate` and `error_component_value_true`). Kind: semantic. Confidence: high.

### IMD-COND-002: The result

- **Inputs:** a component condition, a stack that is not the empty stack, and the world.
- **Behavior:**
  1. The condition is true when the data component predicate passes for the stack. Else it is
     false.
  2. The predicate tests the effective components of the stack. A removal entry of the
     component patch thus removes the component from the test.
  3. When `predicate` names a predicate type, the rules of `predicates.md`, sections 3.2 and
     3.3, give the result (PRED-ITM-007 to PRED-ITM-023).
  4. When `predicate` names a component type, the predicate passes when the stack has that
     component (PRED-ITM-006).
- **Postconditions:** the result depends only on the effective components of the stack and on
  the registries and tags of the world. It does not depend on an entity, a position, the
  display context, the time or a random value.

Provenance: `source_suggested_black_box_confirmed` (the artefact of IMD-TEST-001: each
condition with `world_lookup` equal to `none` or `ok`). Kind: semantic. Confidence: high.

### IMD-COND-003: References

- **Inputs:** a reference in the field `value` of a component condition.
- **Behavior:**
  1. A reference to an entry of a data-pack registry names an entry of the world. For example,
     an enchantment of `minecraft:enchantments` is an entry of the enchantment registry of
     the world.
  2. A tag of each registry names the tag of the world.
  3. An identifier of a data-pack registry that the world does not have names no entry. A tag
     that the world does not have contains no entry. The other references of the condition
     keep their meaning.
  4. The load of the item model file does not check a reference of item 1 or item 2.
- **Postconditions:** the result of a condition follows the world. Two worlds with different
  data packs can give different results for one stack. For example, the entry set
  `["minecraft:sharpness", "mcrs:unknown"]` of an enchantment predicate passes for a stack with
  `minecraft:sharpness` 1 in a world without the enchantment `mcrs:unknown`.

Provenance: `source_suggested_black_box_confirmed` for items 1 and 2 with references that the
world has (the artefact of IMD-TEST-001: the conditions `sharpness_min_2` and `curse_tag`).
`design` for item 3, and for item 4 with a tag of a static registry (IMD-DEV-001, IMD-DEV-002).
Reason: a resource pack cannot know the data packs of a world. Kind: semantic for items 1 and 2,
deviation for items 3 and 4. Confidence: medium.

### IMD-COND-004: Content errors

- **Inputs:** an item model file with a component condition.
- **Behavior:** each of these is a content error of the whole item model file:
  1. a field `predicate` or a field `value` that is absent;
  2. an identifier in `predicate` that is in neither of the two registries of IMD-COND-001;
  3. a value that does not have the form of its predicate type, or a value of a component type
     that is not a JSON object;
  4. an identifier of a static registry that the registry does not have, for example the potion
     `mcrs:unknown` in `potion_contents` or the item `mcrs:unknown` in `container`.
- **Postconditions:** the client does not load an item model file with a content error. An item
  whose item model identifier names that file draws the missing item model. The other item
  model files load.

Provenance: `source_suggested_black_box_confirmed` for the content errors (the artefact of
IMD-TEST-001: the conditions whose names start with `error_`). `source_suggested` for the
missing item model. Kind: semantic. Confidence: medium.

---

## 2. Experiments

### IMD-TEST-001: The load and the result of component conditions

- **Inputs:** the conditions and the stacks of the task `dumpItemModelComponent` of
  `tools/vanilla-oracle`. No server and no client run.
- **Behavior:**
  1. Run the task `dumpItemModelComponent` of `tools/vanilla-oracle` with the property
     `oracleOut`. Copy its file to `docs/spec/fixtures/`.
  2. For each condition, the task makes one item model file with a component condition. It
     decodes the file with the decoder of the client, before the task binds any tags.
  3. The task loads the vanilla data pack as the world. It decodes each file again with the
     tags of the world.
  4. The task gives the registries of the world to the resolution step of the game.
  5. The task tests each condition on each stack.
- **Postconditions:** the observed results are in the table. A stack name is in the column
  "True for" when the condition is true for that stack. The stacks are:
  - `stick`, `sword`: `minecraft:stick` and `minecraft:diamond_sword`, with no patch entry;
  - `sword_worn`: `minecraft:diamond_sword` with `minecraft:damage` 1555;
  - `sword_no_damage`: `minecraft:diamond_sword` with a removal entry for `minecraft:damage`;
  - `sword_sharpness_3`, `sword_sharpness_1`: `minecraft:diamond_sword` with the enchantment
    `minecraft:sharpness` at level 3 and at level 1;
  - `sword_binding_curse`: `minecraft:diamond_sword` with `minecraft:binding_curse` 1;
  - `stick_flag`: `minecraft:stick` with `minecraft:custom_data` `{flag:1b}`;
  - `helmet_dyed`: `minecraft:leather_helmet` with `minecraft:dyed_color` 255;
  - `potion_healing`: `minecraft:potion` with the potion `minecraft:healing`;
  - `chest_sword`: `minecraft:chest` with a `minecraft:diamond_sword` in slot 0 of
    `minecraft:container`.

| Condition | `predicate` | `value` | True for |
|-----------|-------------|---------|----------|
| `damage_durability_max_10` | `minecraft:damage` | `{"durability": {"max": 10}}` | `sword_worn` |
| `damage_empty` | `minecraft:damage` | `{}` | each sword but `sword_no_damage`, and `helmet_dyed` |
| `sharpness_min_2` | `minecraft:enchantments` | `[{"enchantments": "minecraft:sharpness", "levels": {"min": 2}}]` | `sword_sharpness_3` |
| `curse_tag` | `minecraft:enchantments` | `[{"enchantments": "#minecraft:curse"}]` | `sword_binding_curse` |
| `unknown_enchantment` | `minecraft:enchantments` | `[{"enchantments": "mcrs:unknown"}]` | none |
| `custom_data_flag` | `minecraft:custom_data` | `"{flag:1b}"` | `stick_flag` |
| `custom_data_empty` | `minecraft:custom_data` | `{}` | each stack |
| `dyed_color_any` | `minecraft:dyed_color` | `{}` | `helmet_dyed` |
| `dyed_color_any_extra` | `minecraft:dyed_color` | `{"rgb": 5}` | `helmet_dyed` |
| `potion_healing` | `minecraft:potion_contents` | `{"potions": "minecraft:healing"}` | `potion_healing` |
| `container_sword` | `minecraft:container` | `{"items": {"contains": [{"items": "minecraft:diamond_sword"}]}}` | `chest_sword` |

  Each of these conditions makes the file a content error, both at the start and with the tags
  of the world:

| Condition | `predicate` | `value` |
|-----------|-------------|---------|
| `error_unknown_key` | `mcrs:unknown` | `{}` |
| `error_no_value` | `minecraft:damage` | absent |
| `error_no_predicate` | absent | `{}` |
| `error_component_value_true` | `minecraft:dyed_color` | `true` |
| `error_unknown_potion` | `minecraft:potion_contents` | `{"potions": "mcrs:unknown"}` |
| `error_unknown_item` | `minecraft:container` | `{"items": {"contains": [{"items": "mcrs:unknown"}]}}` |
| `error_bad_bounds` | `minecraft:damage` | `{"durability": "x"}` |

  The conditions `container_sword_tag`, `container_unknown_tag`, `unknown_enchantment_tag` and
  `sharpness_or_unknown` show the reference behaviour of IMD-DEV-001 and IMD-DEV-002.

Provenance: `black_box_confirmed` (the artefact `docs/spec/fixtures/item-model-component.json`).
Step 4 starts the resolution step of the game from the task, not from a client in a world. Kind:
semantic. Confidence: high.

---

## 3. Known vanilla quirks

None.

---

## 4. Intentional deviations

### IMD-DEV-001: A tag of a static registry at the load

- **Rule:** IMD-COND-003, items 2 and 4.
- **Reference:** the reference checks a tag of a static registry at the load of the item model
  file. A tag that the client does not have at the time of the load makes the file a content
  error. Observed in IMD-TEST-001, which decodes the file before and after the task binds the
  tags of the vanilla data pack. No client ran. `container_sword_tag` with `#minecraft:swords`
  fails the load before the tags, loads with the tags and is true for `chest_sword`.
  `container_unknown_tag` with `#mcrs:unknown` fails the load in both cases.
- **Reason:** the tags of a static registry come from the data packs of the world. The result
  must not depend on the time of the load of the resources.
- **Visible to the client:** yes, for a resource pack with such a tag. The item then draws the
  missing item model. This result follows from IMD-COND-004 and was not observed in a client. The
  vanilla resource pack has no component condition.
- **Bug reference:** none.
- **Test:** a differential test loads the file with the tags of the world, and compares only
  conditions with tags that the world has.

### IMD-DEV-002: An unknown reference of a data-pack registry

- **Rule:** IMD-COND-003, item 3.
- **Reference:** when one reference of a condition names no entry or no tag of the world, the
  reference resolves no reference of that condition. Each identifier of a data-pack registry in
  the condition then names no entry, also an identifier that the world has. A tag of a
  data-pack registry that the world does not have stops the test with an error. Observed in IMD-TEST-001:
  `sharpness_or_unknown` is true for no stack, and `unknown_enchantment_tag` stops with an error
  for each stack.
- **Reason:** an unknown entry of a data pack must not change the meaning of the other
  references, and it must not stop the draw of an item.
- **Visible to the client:** yes, for a resource pack with a reference that the world does not
  have. The condition is false for each stack, also for a stack that a known reference of the
  condition names. The effect of the error of an unknown tag in a client was not observed. The
  vanilla resource pack has no component condition.
- **Bug reference:** none.
- **Test:** a differential test compares only conditions whose references the world has.

---

## 5. Unresolved

None.
