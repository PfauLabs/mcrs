# Item models of the client: behavioural specification

An item model file of the client resource pack tells how the client draws a stack. A condition
model in that file selects one of two item models with a test on the stack. A select model in that
file selects one of many item models with a value of the stack. This document states two items.
The first is the test `minecraft:component` of a condition model. It tests the data components of
the stack with one data component predicate. The second is the select property
`minecraft:component` of a select model. It compares one data component of the stack with the case
values of the model.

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
- **Select model**: an item model of the type `minecraft:select`. It has the field `property`, the
  fields of that property, the field `cases` and the optional field `fallback`. It reads one value
  of the stack with the property. It draws the item model of the case that matches that value.
  Else it draws `fallback`.
- **Case**: an object with the fields `when` and `model`.
- **Case value**: a value in the field `when` of a case. The field `when` holds one case value or a
  list of case values.
- **Component select**: a select model with the property `minecraft:component`. Its field
  `component` names a component type.
- **Stack value**: the effective component of the stack for the component type of a component
  select. A stack has no stack value when it has no such component.
- **Saved form**, **saved type**, **prototype**: as `item-stack.md` defines them.
- **Data component predicate**, **predicate type**: as `registry-fields.md` (REG-FLD-597) and
  `predicates.md`, section 3.3, define them.
- **Pass**, **fail**: as `predicates.md`, section 0.1, defines them.
- **World**: the world that the client is in. Its registries are the entries of the registry
  data packets. Its tags are the tags of the update tags packets (`registry.md`).
- **Reference**: an identifier or a tag that names entries of a registry. It is in the field
  `value` of a component condition or in a case value of a component select.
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

- `docs/spec/fixtures/item-model-select.json`: the results of experiment IMD-TEST-002. The task
  `dumpItemModelSelect` of `tools/vanilla-oracle` writes it to the directory of the property
  `oracleOut`. It lists the stacks of the experiment and the component types that have no saved
  form. For each component select, it gives the result of the load. For a component select that
  loads, it gives the case values that each world keeps and the case that each stack selects in
  each world.

### 0.4 ID prefixes

| Prefix | Subject |
|--------|---------|
| `IMD-COND` | the component condition |
| `IMD-SEL` | the component select |
| `IMD-VAL` | the values that all item model files share |
| `IMD-TEST` | experiments |
| `IMD-DEV` | intentional deviations |

### 0.5 Scope

This document covers the component condition, the component select, the JSON values of an item
model file and the forms of a transformation. The other item model
types, the tint sources and the draw of an item model are not in its scope. The other properties
of a condition model and of a select model are also not in its scope.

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

## 2. The component select

The component select draws the item model of one case. The case depends on the value of one data
component of the stack. For example, this select draws `models/a` for a stack with only the
enchantment `minecraft:sharpness` at level 1, and `models/b` for each other stack:

```json
{
  "model": {
    "type": "minecraft:select",
    "property": "minecraft:component",
    "component": "minecraft:enchantments",
    "cases": [
      { "when": { "minecraft:sharpness": 1 }, "model": { "type": "minecraft:model", "model": "models/a" } }
    ],
    "fallback": { "type": "minecraft:model", "model": "models/b" }
  }
}
```

### IMD-SEL-001: Fields

- **Inputs:** a component select in an item model file.
- **Behavior:**
  1. The field `component` is the identifier of a component type. A name without a namespace has
     the namespace `minecraft`.
  2. The field `cases` is a list of cases. The list must have at least one case.
  3. Each case has the fields `when` and `model`. Both fields are necessary.
  4. The field `when` holds one case value or a list of case values. The list must have at least
     one element.
  5. The client first reads a JSON list in `when` as a list of case values. When that fails, it
     reads the JSON value as one case value.
  6. A case value is a value of the component type in its saved form.
  7. The field `fallback` is an item model. It is optional.
- **Postconditions:** a component type whose saved form is a list shows the effect of item 5. For
  `minecraft:lore`, `"when": ["a", "b"]` is one case value with two lines. For the same type,
  `"when": [["a"], ["b"]]` is two case values with one line each.

Provenance: `source_suggested_black_box_confirmed` (the artefact of IMD-TEST-002: the files
`bare_component_name`, `lore_one_value`, `lore_two_values`, `error_missing_component`,
`error_missing_cases`, `error_no_cases`, `error_case_without_when`, `error_case_without_model` and
`error_empty_when`). Kind: semantic. Confidence: high.

### IMD-SEL-002: The component type

- **Inputs:** the field `component` of a component select.
- **Behavior:**
  1. The identifier must name an entry of the registry `minecraft:data_component_type`.
  2. The component type must be a saved type. `item-stack.md` (STK-TYP-002) lists the component
     types that are not saved types.
  3. When one of these two conditions is false, the file has a content error (IMD-SEL-003).
- **Postconditions:** the case values have the saved form of the component type. A later version
  of the game can add a component type. A component select with that type reads its case values
  with the saved form of that type. An implementation must read the component types without a
  saved form from its registry. It must not keep a fixed list.

Provenance: `source_suggested_black_box_confirmed` (the artefact of IMD-TEST-002: the file
`error_unknown_component`, and one file `error_transient <id>` for each entry of the list
`transient_components`). Kind: semantic. Confidence: high.

### IMD-SEL-003: Content errors

- **Inputs:** an item model file with a component select.
- **Behavior:** each of these is a content error of the whole item model file:
  1. a field `component` or a field `cases` that is absent;
  2. a list `cases` with no case;
  3. a case with no field `when` or no field `model`;
  4. a field `when` that is an empty list;
  5. a field `component` that violates IMD-SEL-002;
  6. a case value that is not a valid saved form of the component type, for example an enchantment
     level of 0;
  7. a case value that names an entry of a static registry that the registry does not have, for
     example the potion `mcrs:unknown` in `minecraft:potion_contents`;
  8. two case values that are equal (IMD-SEL-006), in one list `when` or in two cases.
- **Postconditions:** one case value with an error is an error of the whole file. The client does
  not skip that case value or that case. The valid cases do not save the file. The client does not
  load an item model file with a content error. An item whose item model identifier names that file
  draws the missing item model. The other item model files load. For item 8, the client compares
  an identifier of a data-pack registry as written. It does not look up that identifier in the world
  (IMD-SEL-004). Two case values with the unknown entry `mcrs:custom` are thus equal.

Provenance: `source_suggested_black_box_confirmed` for the content errors (the artefact of
IMD-TEST-002: the files whose names start with `error_`). `source_suggested` for the missing item
model. Kind: semantic. Confidence: medium.

### IMD-SEL-004: Entries of a data-pack registry

- **Inputs:** a case value with a reference to an entry or a tag of a data-pack registry, and the
  world. For example, an enchantment of `minecraft:enchantments`, or a damage type tag in
  `minecraft:damage_resistant`.
- **Behavior:**
  1. The load of the item model file does not check the reference. The load needs no world. The
     file loads in each world, also when the world does not have the entry or the tag.
  2. The client reads each case value against the registries of the world that it is in. A case
     value whose references the world has can match a stack.
  3. A case value with a reference that the world does not have matches no stack. It is not an
     error. It does not change the other case values of the case, the other cases or the load of
     the file.
  4. The client judges each case value alone. In a list `when`, a case value that the world does
     not have leaves the other case values of the list in force.
  5. The client reads the case values again for each world that it joins, with the registries of
     that world. The result of an earlier world does not stay.
  6. A new load of the resource set loads the item model files again. Items 1 to 5 then apply to
     the new files.
- **Postconditions:** two worlds with different data packs can select different cases for one
  stack. For example, the case `{"mcrs:custom": 1}` for `minecraft:enchantments` matches no stack
  in a world without the enchantment `mcrs:custom`. In a world with that enchantment, it matches the
  stack that has only `mcrs:custom` at level 1. A case `{"minecraft:sharpness": 1}` in the same
  select matches the stack with only `minecraft:sharpness` at level 1 in both worlds.

Provenance: `source_suggested_black_box_confirmed` for items 1 to 5 (the artefact of
IMD-TEST-002: the files `ench_unknown_first`, `ench_unknown_only`, `ench_list_when`,
`ench_mixed_map`, `resistant_tag`, `resistant_tag_unknown` and `resistant_tag_list_when`, in the
runs `A`, `B` and `A_again`). The oracle fakes the world, and no client ran. `source_suggested` for
item 6, and for the join of a world in a vanilla client (section 6). Kind: semantic. Confidence:
medium.

### IMD-SEL-005: Entries of a static registry and tags

- **Inputs:** a case value with a reference to an entry or a tag of a static registry. For
  example, a potion in `minecraft:potion_contents`, or an item tag in `minecraft:repairable`.
- **Behavior:**
  1. A case value that names an entry of a static registry is checked at the load of the file
     (IMD-SEL-003, item 7). The check needs no world.
  2. A tag of a static registry names the tag of the world. The load does not check the tag.
  3. A tag that the world does not have contains no entry. The case value with that tag matches
     no stack.
  4. Two references to a tag are equal when the identifiers of the two tags are equal.
- **Postconditions:** the case value `{"items": "#minecraft:diamond_tool_materials"}` for
  `minecraft:repairable` matches a stack that has that component with that tag. The stack
  `minecraft:diamond_sword` with no patch entry is such a stack.

Provenance: `source_suggested_black_box_confirmed` for item 1 and for the match of item 4 (the
artefact of IMD-TEST-002: the files `potion_healing`, `error_unknown_potion` and `repairable_tag`).
`design` for items 2 and 3, because the reference differs (IMD-DEV-003). Reason: the tags of a
static registry come from the data packs of the world, as IMD-COND-003 states. Kind: semantic for
items 1 and 4, deviation for items 2 and 3. Confidence: medium.

### IMD-SEL-006: How a stack value matches a case value

- **Inputs:** a stack value, and a case value that the world keeps (IMD-SEL-004).
- **Behavior:**
  1. The stack value matches the case value when the two are equal as `item-stack.md` states
     (STK-PAT-007). The saved forms that the writer gives are equal as trees.
  2. The order of the keys of a map has no effect. The order of the elements of a list has an
     effect.
  3. The match is for the whole value. A case value is not a subset test. The case value
     `{"minecraft:sharpness": 1}` does not match a stack with `minecraft:sharpness` 1 and
     `minecraft:fire_aspect` 1.
  4. The exception of TXT-EQ-005 does not apply. A text with the named colour `red` and a text
     with the colour `#FF5555` are different values, because their saved forms differ.
  5. Two numbers of different kinds in free NBT are different values (STK-EQ-006). The case value
     `"{flag:1b}"` for `minecraft:custom_data` does not match the stack value `{flag:1}`.
  6. A text in the saved form `"x"` and a text in the saved form `{"text": "x"}` are equal
     (TXT-EQ-007).
- **Postconditions:** at most one case matches a stack value, because IMD-SEL-003 item 8 rejects
  two equal case values.

Provenance: `source_suggested_black_box_confirmed` (the artefact of IMD-TEST-002: the files
`ench_known`, `ench_two`, `name_red`, `name_rgb`, `name_string`, `name_text_object`,
`name_red_and_rgb`, `custom_data_flag`, `damage_int`, `lore_one_value` and `lore_two_values`). Kind:
semantic. Confidence: high. Item 4 differs from TXT-EQ-006 on purpose. That rule states the merge
of two stacks, and this rule states the choice of a case.

### IMD-SEL-007: The result

- **Inputs:** a component select, a stack that is not the empty stack, and the world.
- **Behavior:**
  1. The stack value is the effective component of the stack (STK-PAT-002). It is the component of
     the value entry of the component patch, or else the component of the prototype. A removal
     entry gives no stack value.
  2. When the stack has a stack value and a case matches (IMD-SEL-006), the component select draws
     the item model of that case.
  3. When the stack has a stack value and no case matches, it draws `fallback`.
  4. When the stack has no stack value, it draws `fallback`. The component select has no default
     value of its own.
  5. When the field `fallback` is absent, items 3 and 4 draw the missing item model.
- **Postconditions:** the result depends only on the effective components of the stack and on the
  registries and tags of the world. It does not depend on an entity, a position, the display
  context, the time or a random value. The case value `{}` for `minecraft:enchantments` matches a
  stack with no patch entry for that type, because each prototype has the component (STK-PRO-004).
  The same case value does not match a stack with a removal entry. The case value `0` for
  `minecraft:damage` matches `minecraft:diamond_sword` with no patch entry. It does not match
  `minecraft:stick`, which has no such component.

Provenance: `source_suggested_black_box_confirmed` (the artefact of IMD-TEST-002: the files
`ench_empty_map`, `ench_no_fallback`, `damage_int`, `unbreakable_unit` and `potion_healing`). The
stacks have no patch entry, a removal entry, or an item with no such component. Kind: semantic.
Confidence: high.

### IMD-SEL-008: A draw with no world

- **Inputs:** a component select, a stack, and no world.
- **Behavior:**
  1. A case value with no reference to an entry or a tag of a data-pack registry matches as
     IMD-SEL-006 states.
  2. A case value with such a reference matches no stack.
  3. The result for a stack that no case value matches is as IMD-SEL-007 states.
- **Postconditions:** a user of the library, for example a viewer of item models, can draw a stack
  with no world. In that draw, the case `{"minecraft:sharpness": 1}` for `minecraft:enchantments`
  does not match a stack with `minecraft:sharpness` at level 1. The case `{}` for the same
  component type matches a stack with no enchantment. This is also true in a file that has a
  second case with an unknown entry.

Provenance: `source_suggested_black_box_confirmed` (the artefact of IMD-TEST-002: the run
`no_world` of the files `ench_known`, `ench_empty_and_unknown` and `resistant_tag`). Kind:
semantic. Confidence: medium.

---

## 3. Values that all item model files share

### IMD-VAL-001: Fields of an item model file

- **Inputs:** an item model file.
- **Behavior:** RPL-DEF-003 of `resource-pack-layers.md` applies to the file, and to each item
  model, tint source, case, range entry and special model in it. Thus an unknown field has no effect,
  and an optional field with the value `null` takes its default.
- **Exception:** the values of a component have the rules of their type. These are the case values of
  a component select and the field `value` of a component condition. The client reads them from the
  JSON value. Thus a boolean component refuses `1`, and an integer component refuses `true`.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: RPL-EXP-09 of
`resource-pack-layers.md`, and the select cases `"when": 1` for `minecraft:enchantment_glint_override`
and `"when": true` for `minecraft:max_stack_size`. It has no run.

### IMD-VAL-002: The forms of a transformation

- **Inputs:** the optional field `transformation` of an item model.
- **Behavior:**
  1. A transformation has one of two forms. The client tries them in this order:
     - an object with the four required fields of the table;
     - a list of exactly 16 numbers: the matrix of 4 × 4 numbers, row by row.

| Field | Type |
|-------|------|
| `translation` | list of 3 numbers |
| `left_rotation` | rotation |
| `scale` | list of 3 numbers |
| `right_rotation` | rotation |

  2. A rotation has one of two forms. The client tries them in this order:
     - a list of exactly 4 numbers `[x, y, z, w]`: a quaternion. The client divides it by its
       length;
     - an object with the required fields `angle`, a number in radians, and `axis`, a list of
       3 numbers.
  3. Another value is a content error of the file. A list of the four values of the object form is
     not a transformation, and `[0.5, [0, 1, 0]]` is not a rotation.
- **Postconditions:** the object form applies `right_rotation` first, then `scale`, then
  `left_rotation`, then `translation`.

Provenance: `source_suggested`. Kind: semantic. Confidence: high for items 1 and 2, medium for item
3. Experiment: decode one file for each form and for each refused list. It has no run.

---

## 4. Experiments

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

### IMD-TEST-002: The load and the result of component selects

- **Inputs:** the files and the stacks of the task `dumpItemModelSelect` of
  `tools/vanilla-oracle`. No server and no client run.
- **Behavior:**
  1. Run the task `dumpItemModelSelect` of `tools/vanilla-oracle` with the property `oracleOut`.
     Copy its file to `docs/spec/fixtures/`.
  2. For each file, the task makes one item model file with a component select. Each case model is
     the empty item model. The task decodes the file as the resource loader of the client does,
     before it binds any tags.
  3. The task loads two worlds. World `A` is the vanilla data pack. World `B` is the vanilla data
     pack with the enchantment `mcrs:custom` added. The task decodes each file again with the tags
     of the world.
  4. For a file that loads, the task bakes the select model one time. It then asks the baked model
     for the case of each stack in four runs, in this order: world `A`, world `B`, world `A`
     again (`A_again`) and no world (`no_world`). Each run in a world has its own level object with
     the registries of that world.
  5. For each case value, the task also reads the case value against the registries of the world.
     It records whether the world keeps the case value.
- **Postconditions:** the observed results are in the artefact. The stacks are
  `minecraft:diamond_sword` with a patch, `minecraft:potion`, `minecraft:stick` and
  `minecraft:netherite_sword`. The task does not test `netherite_sword` in world `B`, because the
  prototype components of the items come from world `A`. A file whose name starts with `error_`
  has a content error, both at the start and with the tags of the world. The other files are in
  the table.

| Files | Component type | What the files show |
|-------|----------------|---------------------|
| `ench_known`, `ench_two`, `bare_component_name` | `minecraft:enchantments` | a match of the whole value, and a bare name |
| `ench_unknown_first`, `ench_unknown_only`, `ench_list_when`, `ench_mixed_map` | `minecraft:enchantments` | an entry that only world `B` has |
| `ench_empty_map`, `ench_empty_and_unknown`, `ench_no_fallback` | `minecraft:enchantments` | the prototype value, a removal entry and an absent `fallback` |
| `resistant_tag`, `resistant_tag_unknown`, `resistant_tag_list_when` | `minecraft:damage_resistant` | a tag of a data-pack registry |
| `repairable_tag`, `repairable_tag_unknown`, `potion_healing` | `minecraft:repairable`, `minecraft:potion_contents` | a static registry |
| `damage_int`, `unbreakable_unit`, `custom_data_flag` | `minecraft:damage`, `minecraft:unbreakable`, `minecraft:custom_data` | the match of a number, a unit and free NBT |
| `name_red`, `name_rgb`, `name_text_object`, `name_string`, `name_red_and_rgb` | `minecraft:custom_name` | the match of texts |
| `lore_one_value`, `lore_two_values` | `minecraft:lore` | the form of `when` for a list |

Provenance: `black_box_confirmed` (the artefact `docs/spec/fixtures/item-model-select.json`). The
task fakes the level object of the client and runs the baked model of the game on it. It starts
neither a client nor a server. Kind: semantic. Confidence: high.

---

## 5. Known vanilla quirks

None.

---

## 6. Intentional deviations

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

### IMD-DEV-003: A tag of a static registry in a case value

- **Rule:** IMD-SEL-005, items 2 and 3.
- **Reference:** the load of a case value with a tag of a static registry succeeds when the
  registry knows the tag. It fails when the registry does not know the tag. Observed in IMD-TEST-002, which decodes the
  file before and after the task binds the tags of the vanilla data pack. `repairable_tag` loads at
  both times. `repairable_tag_unknown` with `#mcrs:unknown` fails the load at both times. IMD-DEV-001
  shows a tag of the same kind of registry that fails at the start. No client ran, so the set of
  tags that a client knows at the time of the load is not observed.
- **Reason:** the tags of a static registry come from the data packs of the world. The result must
  not depend on the time of the load of the resources.
- **Visible to the client:** yes, for a resource pack with a tag that the world does not have. The
  reference draws the missing item model. mcrs draws `fallback`. The vanilla resource pack has no
  component select.
- **Bug reference:** none.
- **Test:** a differential test compares only files whose tags the world has.

---

## 7. Unresolved

- **U1: no client run of a component select.** The results of IMD-SEL-004 (items 5 and 6),
  IMD-SEL-005 and IMD-DEV-003 come from the oracle and from the reference. No vanilla client ran
  a resource pack with a component select. To close this point:
  1. Make a resource pack with a component select on `minecraft:enchantments` for
     `minecraft:diamond_sword`. Give the select a case for `minecraft:sharpness` 1, a case for an
     enchantment that only one data pack adds, and a `fallback`.
  2. Start a vanilla server with a data pack that adds that enchantment. Join with the resource
     pack, and hold a sword with each enchantment in turn. Record the model that the client draws.
  3. Start a vanilla server without that data pack. Join, and record the model of the sword with
     `minecraft:sharpness` 1.
  4. Reload the resource packs in the world, and record the models again.
  5. Add a case with a tag that no world has to a second file, and record the model of the item.
