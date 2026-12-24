# Item models of the client: behavioural specification

An item model file of the client resource pack tells how the client draws a stack. A condition
model in that file selects one of two item models with a test on the stack. A select model in that
file selects one of many item models with a value of the stack or of the context. A range dispatch
model selects an item model from a numeric value and sorted thresholds. This document states:

- the condition properties `minecraft:component` and `minecraft:has_component`;
- the select properties `minecraft:component` and `minecraft:context_dimension`;
- the range dispatch model and its properties `minecraft:time` and `minecraft:compass`;
- how GUI slots refresh dynamic item models when game state changes.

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
- **Range dispatch model**: an item model of the type `minecraft:range_dispatch`. It has the field
  `property`, the fields of that property, the optional field `scale`, the field `entries` and the
  optional field `fallback`.
- **Range entry**: one object in `entries` of a range dispatch model. It has the fields `threshold`
  and `model`.
- **Holder**: the entity that holds or displays a stack during one draw, or none. A holder has a
  world, a 3D position in doubles, a display yaw in degrees and an entity kind.
- **Display yaw**: the horizontal angle of a holder in degrees, with the yaw convention of
  `client-entities.md`, section 0.1 (`0` faces +Z, `90` faces −X). It is head yaw for the local
  player, body yaw for each other living entity, and entity yaw for a generic non-living entity.
- **Global position**: a pair of a dimension identifier and a block position (`item-stack.md`,
  STK-SHP-039).
- **World spawn**: the default spawn global position of the client world. The packet
  `set_default_spawn_position` (packet id `100`, `dimension-change.md`, DIM-CHG-010) sets it.
- **Last death position**: the optional global position of the last death of the local player. The
  packets `login` (packet id `51`) and `respawn` (packet id `85`) carry it.
- **Game time**, **runs normally**: as `client-weather-time.md`, section 0.1 and CWT-TIM-004,
  define them.
- **Local player**, **living entity**, **frame**, **tick**: as `client-entities.md`, section 0.1,
  define them.
- **Hotbar**, **off-hand slot**: as `client-hotbar.md`, section 0.1, define them.
- **Menu screen**, **slot**, **cursor stack**: as `client-container-screen.md`, section 0.1,
  define them.
- **Draw seed**: a signed 32-bit integer that the caller passes to one draw of an item model.
- **Needle filter**: a stateful spring filter with angle `r`, rate `v`, last tick `t_last`, and
  decay factor `d` (IMD-TIME-003).
- **Float**: an IEEE 754 binary32 number. **Double**: an IEEE 754 binary64 number.
- **`mod_pos(a, m)`**: `((a mod m) + m) mod m` in float arithmetic. Here `a mod m` is the float
  remainder of `a` by `m` with the sign of `a`.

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

- The client jar: `assets/minecraft/items/clock.json`, `assets/minecraft/items/compass.json` and
  `assets/minecraft/items/recovery_compass.json`. Also all 1686 files under
  `assets/minecraft/items/`, the clock and compass textures under
  `assets/minecraft/textures/item/`, `data/minecraft/timeline/day.json`,
  `data/minecraft/timeline/moon.json`, and `data/minecraft/dimension_type/*.json`.

- `assets/mcrs/reports/packets.json`: the protocol ids `51` (`login`), `85` (`respawn`) and
  `100` (`set_default_spawn_position`).

### 0.4 ID prefixes

| Prefix | Subject |
|--------|---------|
| `IMD-COND` | the component condition |
| `IMD-SEL` | the component select |
| `IMD-RNG` | the range dispatch model |
| `IMD-TIME` | the `minecraft:time` range property and the needle filter |
| `IMD-CMP` | the `minecraft:compass` range property |
| `IMD-CTX` | context properties and dynamic GUI slot evaluation |
| `IMD-TEST` | experiments |
| `IMD-DEV` | intentional deviations |

### 0.5 Scope

In scope:

- the condition properties `minecraft:component` and `minecraft:has_component`;
- the select properties `minecraft:component` and `minecraft:context_dimension`;
- the range dispatch model (`minecraft:range_dispatch`);
- the range properties `minecraft:time` and `minecraft:compass`;
- dynamic evaluation of item models in hotbar slots, menu screen slots and cursor stacks.

Out of scope: the other item model types, the tint sources, and the geometry draw of an item
model. The other properties of condition, select and range dispatch models are also out of scope.

The table below lists every property in the 1686 item model files under `assets/minecraft/items/`
of the client jar. Inspection of the client jar confirms this list:

| Model type | Property | Vanilla items | State read |
|------------|----------|---------------|------------|
| `minecraft:condition` | `minecraft:broken` | `elytra` (1) | stack durability |
| `minecraft:condition` | `minecraft:bundle/has_selected_item` | bundles (17) | stack bundle selection |
| `minecraft:condition` | `minecraft:fishing_rod/cast` | `fishing_rod` (1) | holder active bobber |
| `minecraft:condition` | `minecraft:has_component` | `compass`, `wolf_armor` (2) | stack components |
| `minecraft:condition` | `minecraft:using_item` | `bow`, `crossbow`, `goat_horn`, `shield`, `trident` (5) | holder active use stack |
| `minecraft:range_dispatch` | `minecraft:compass` | `compass`, `recovery_compass` (2) | world spawn, dimension, game time, tick run state, holder position and yaw, death position, stack tracker, draw seed |
| `minecraft:range_dispatch` | `minecraft:crossbow/pull` | `crossbow` (1) | holder active use ticks, stack charge |
| `minecraft:range_dispatch` | `minecraft:time` | `clock` (1) | world `visual/sun_angle` (or `visual/moon_phase`), game time, holder position |
| `minecraft:range_dispatch` | `minecraft:use_cycle` | `brush` (1) | holder active use ticks |
| `minecraft:range_dispatch` | `minecraft:use_duration` | `bow` (1) | holder active use ticks |
| `minecraft:select` | `minecraft:block_state` | 12 block items | stack `minecraft:block_state` |
| `minecraft:select` | `minecraft:charge_type` | `crossbow` (1) | stack `minecraft:charged_projectiles` |
| `minecraft:select` | `minecraft:context_dimension` | `clock` (1) | world dimension id |
| `minecraft:select` | `minecraft:display_context` | 26 items (bundles, spears, spyglass, trident) | draw display context |
| `minecraft:select` | `minecraft:local_time` | `chest`, `trapped_chest` (2) | local calendar date |
| `minecraft:select` | `minecraft:trim_material` | 29 armour items | stack `minecraft:trim` |

The range properties `minecraft:bundle/fullness`, `minecraft:cooldown`, `minecraft:count`,
`minecraft:custom_model_data` and `minecraft:damage` exist in the client registry. Zero vanilla
item model files use them.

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
item 6, and for the join of a world in a vanilla client (section 10). Kind: semantic. Confidence:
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

## 3. The range dispatch model

A range dispatch model reads one float from its property and multiplies that float by `scale`. It
then selects the entry with the highest threshold that does not exceed that product.

### IMD-RNG-001: Fields and load

- **Inputs:** a range dispatch model in an item model file.
- **Behavior:**
  1. The field `property` is the identifier of a range property. A name without a namespace has the
     namespace `minecraft` (REG-ID-001). The property fields sit in the same JSON object.
  2. The field `scale` is an optional float. Its default value is `1.0`.
  3. The field `entries` is a JSON list of range entries. The list can be empty.
  4. Each range entry has the required fields `threshold` (a float) and `model` (an item model).
  5. The field `fallback` is an optional item model. When `fallback` is absent, the fallback model
     is the missing item model.
  6. At load time, the client sorts `entries` in order of `threshold` from low to high, with
     double comparison.
  7. Each of these is a content error of the whole item model file:
     - an absent `property` or `entries` field;
     - an unknown `property` identifier, or invalid property fields;
     - a range entry with an absent or non-numeric `threshold` or an invalid `model`;
     - a non-numeric `scale`.
- **Postconditions:** the client does not load an item model file with a content error. An item
  whose item model identifier names that file draws the missing item model.

Provenance: `black_box_confirmed` for `property`, `scale` and `entries` of
`assets/minecraft/items/clock.json`, `compass.json` and `recovery_compass.json` (client jar).
`source_suggested` for default `scale`, optional `fallback`, empty `entries`, sort order and
content errors (section 10, U2). Kind: semantic. Confidence: medium.

### IMD-RNG-002: Threshold selection

- **Inputs:** a loaded range dispatch model, a stack that is not the empty stack, an optional
  world, an optional holder, and a draw seed.
- **Behavior:**
  1. Evaluate the property to obtain a float `p`.
  2. Compute `s = p · scale` in float arithmetic.
  3. If `s` is `NaN`, draw `fallback`.
  4. Else find the last range entry in sorted order whose `threshold <= s`.
  5. If such an entry exists, draw its `model`.
  6. Else draw `fallback`.
- **Edge cases:**
  - When `entries` has 16 or more entries and two entries share the exact same `threshold`, which
    duplicate entry wins is unspecified. Vanilla item model files have distinct thresholds.
  - When `entries` is empty, step 6 always draws `fallback`.

Provenance: `source_suggested` (section 10, U2). Kind: semantic; unspecified for duplicate
thresholds among 16 or more entries. Confidence: medium.

---

## 4. The `minecraft:time` range property

### IMD-TIME-001: Fields and content errors

- **Inputs:** a `minecraft:time` range property in an item model file.
- **Behavior:**
  1. The field `source` is a required string. Its valid values are `"daytime"`, `"moon_phase"` and
     `"random"`.
  2. The field `wobble` is an optional boolean. Its default value is `true`.
  3. An absent `source`, another value of `source`, or a non-boolean `wobble` is a content error of
     the whole item model file.
- **Postconditions:** the load rejects an item model file with a content error (IMD-RNG-001).

Provenance: `black_box_confirmed` for `"daytime"`, `"random"` and omitted `wobble`
(`assets/minecraft/items/clock.json`, client jar). `source_suggested` for `"moon_phase"`, default
`wobble`, and content errors (section 10, U2). Kind: semantic. Confidence: medium.

### IMD-TIME-002: Target value for each source

- **Inputs:** a `minecraft:time` property, a stack, an optional world, and an optional holder.
- **Behavior:**
  1. If the holder is absent, return `0.0` at once. Do not update the needle filter.
  2. If the world is absent, use the world of the holder when it is a client world. Else return
     `0.0` at once and do not update the needle filter.
  3. Compute the float target `u` from `source`:
     - `"daytime"`: read `minecraft:visual/sun_angle` of the world at the holder position for the
       current tick, with no partial-tick interpolation. Its default is `0.0`
       (`environment-attributes.md`, ENVA-TYPE-006). Divide that angle by `360.0` in float
       arithmetic.
     - `"moon_phase"`: read `minecraft:visual/moon_phase` of the world at the holder position for
       the current tick. Map the phase to an integer index in `0..7`, convert that index to float,
       and divide by `8.0`:

| Phase | Index | Target `u` |
|-------|-------|------------|
| `full_moon` | `0` | `0.0` |
| `waning_gibbous` | `1` | `0.125` |
| `third_quarter` | `2` | `0.25` |
| `waning_crescent` | `3` | `0.375` |
| `new_moon` | `4` | `0.5` |
| `waxing_crescent` | `5` | `0.625` |
| `first_quarter` | `6` | `0.75` |
| `waxing_gibbous` | `7` | `0.875` |

     - `"random"`: draw a uniform random float in `[0.0, 1.0)`.
  4. Pass `u`, the current `game_time` of the world, `wobble`, and decay factor `d = 0.9` to the
     needle filter of this property instance (IMD-TIME-003). Return the filter output.
- **Postconditions:**
  - `minecraft:time` with `"daytime"` does not inspect dimension type flags (such as
    `has_fixed_time` or `default_clock`) to trigger a random spin.
  - In `assets/minecraft/items/clock.json`, a `minecraft:select` model on
    `minecraft:context_dimension` (IMD-CTX-001) selects `"daytime"` in `minecraft:overworld`. Its
    `fallback` selects `"random"` in `minecraft:the_nether`, `minecraft:the_end`, custom
    dimensions, and with no world.
  - Both branches of `clock.json` use `scale: 64.0` and 65 entries. Threshold `0.0` and `63.5` map
    to `minecraft:item/clock_00`. Threshold `k − 0.5` maps to `minecraft:item/clock_<k>` for `k`
    from `1` to `63`.
  - In `data/minecraft/timeline/day.json`, the `minecraft:overworld` clock has period `24000` and
    tracks `minecraft:visual/sun_angle` with keyframes `(6000, 360.0)` and `(6000, 0.0)` and
    cubic-bezier ease `[0.362, 0.241, 0.638, 0.759]`. Tick `6000` (noon) gives `0.0` degrees
    (`u = 0.0`, `clock_00`, sun at top). Tick `18000` (midnight) gives `180.0` degrees (`u = 0.5`,
    `clock_32`, moon at top).
  - In `data/minecraft/timeline/moon.json`, the `minecraft:overworld` clock has period `192000` and
    steps `minecraft:visual/moon_phase` through indices `0` to `7` every `24000` ticks.
  - The draw seed has no effect on `minecraft:time`.

Provenance: `black_box_confirmed` for `assets/minecraft/items/clock.json`, textures `clock_00` and
`clock_32`, `data/minecraft/timeline/day.json` and `data/minecraft/timeline/moon.json` (client
jar). `source_suggested` for the runtime formulas, phase table, and absent-holder return `0.0`
(section 10, U2). Kind: semantic. Confidence: medium.

### IMD-TIME-003: The needle filter and `wobble`

- **Inputs:** a needle filter `(r, v, t_last)` with decay factor `d`, flag `wobble`, current
  `game_time` (signed 64-bit integer), and float target `u`.
- **Initial state:** when an item model loads, each needle filter starts with `r = 0.0`, `v = 0.0`
  and `t_last = 0`.
- **State scope:** one needle filter belongs to the loaded property instance of one range dispatch
  node. All draws that evaluate that node share that filter. It is not per stack and not per slot.
- **Behavior:**
  1. When `wobble` is `true`:
     - If `t_last != game_time`, set `t_last = game_time` and compute in float arithmetic:
       - `delta = mod_pos(u − r + 0.5, 1.0) − 0.5`
       - `v = (v + delta · 0.1) · d`
       - `r = mod_pos(r + v, 1.0)`
     - If `t_last == game_time`, keep `r` and `v` unchanged.
     - Return `r`.
  2. When `wobble` is `false`:
     - On every draw, with no `game_time` check and no `mod_pos` wrap, set `r = u`.
     - Return `r`.
- **Edge cases:**
  - Because `t_last` starts at `0`, a filter with `wobble` equal to `true` holds `r = 0.0` while
    `game_time` equals `0`.
  - When `game_time` stops (singleplayer pause or frozen tick rate, CWT-TIM-004), `wobble: true`
    holds its last `r` after the first draw of that tick. With `wobble: false`, every draw updates
    `r`.
  - Because step 1 tests `t_last != game_time`, a `set_time` jump to another `game_time` (forward
    or backward) triggers one filter step on the next draw.

Provenance: `source_suggested` (section 10, U2). Kind: semantic. Confidence: medium.

---

## 5. The `minecraft:compass` range property

### IMD-CMP-001: Fields and content errors

- **Inputs:** a `minecraft:compass` range property in an item model file.
- **Behavior:**
  1. The field `target` is a required string. Its valid values are `"spawn"`, `"lodestone"`,
     `"recovery"` and `"none"`.
  2. The field `wobble` is an optional boolean. Its default value is `true`.
  3. An absent `target`, another value of `target`, or a non-boolean `wobble` is a content error of
     the whole item model file.
- **Postconditions:** the load rejects an item model file with a content error (IMD-RNG-001).

Provenance: `black_box_confirmed` for `"lodestone"`, `"spawn"`, `"recovery"` and omitted `wobble`
(`assets/minecraft/items/compass.json` and `recovery_compass.json`, client jar). `source_suggested`
for `"none"`, default `wobble`, and content errors (section 10, U3). Kind: semantic. Confidence:
medium.

### IMD-CMP-002: Target resolution

- **Inputs:** a `minecraft:compass` property, a stack, an optional world, and an optional holder.
- **Behavior:**
  1. If the holder is absent, return `0.0` at once. Do not update either needle filter.
  2. If the world is absent, use the world of the holder when it is a client world. Else return
     `0.0` at once and do not update either needle filter.
  3. Resolve an optional target global position `(target_dim, (bx, by, bz))` from `target`:
     - `"spawn"`: the world spawn global position of the client world. A new client world starts
       with `(current_dimension, (8, 64, 8))` until `set_default_spawn_position` (packet id `100`,
       `dimension-change.md`, DIM-CHG-010) replaces it. If a received spawn position lies outside
       the world border, the client clamps it to the border centre. The clamped `pos` uses the
       `MOTION_BLOCKING` heightmap (`heightmap.md`, HM-001) at `(floor(center_x), floor(center_z))`.
     - `"lodestone"`: the field `target` of the effective `minecraft:lodestone_tracker` component
       of the stack (`item-stack.md`, STK-SHP-039: optional global position `target`, and boolean
       `tracked` with default `true`). When the component or its `target` field is absent, there is
       no target. The field `tracked` has no effect on client compass evaluation.
     - `"recovery"`: when the holder is a player entity, the last death position of that player
       (from `login` id `51` or `respawn` id `85`). When the holder is not a player or has no last
       death position, there is no target.
     - `"none"`: always no target.
  4. Test the resolved target with IMD-CMP-003. When it is valid, return IMD-CMP-004. Else return
     IMD-CMP-005.
- **Postconditions:** the wire and saved layouts of `minecraft:lodestone_tracker` and of a global
  position are in `item-stack.md`, STK-SHP-039.

Provenance: `black_box_confirmed` for packet ids `51`, `85` and `100`
(`assets/mcrs/reports/packets.json`) and for `minecraft:lodestone_tracker` in
`assets/minecraft/items/compass.json` (client jar). `source_suggested_black_box_confirmed` for the
component layout (`item-stack.md`, STK-SHP-039). `source_suggested` for target resolution, initial
spawn `(8, 64, 8)`, border adjustment, and absent-holder return `0.0` (section 10, U3). Kind:
semantic. Confidence: medium.

### IMD-CMP-003: Target validity

- **Inputs:** an optional target global position `(target_dim, (bx, by, bz))`, and a holder at 3D
  position `(ox, oy, oz)` in a world with dimension identifier `holder_dim`.
- **Behavior:** the target is valid if and only if all three conditions are true:
  1. a target global position is present;
  2. `target_dim` equals `holder_dim`;
  3. the 3D squared distance in double arithmetic from `(ox, oy, oz)` to the block centre
     `(bx + 0.5, by + 0.5, bz + 0.5)` is not less than the float `1.0e-5` widened to double:
     `(bx + 0.5 − ox)² + (by + 0.5 − oy)² + (bz + 0.5 − oz)² >= (double)(1.0e-5_f32)`.
- **Postconditions:**
  - No dimension type flag gates compass validity. In `minecraft:the_nether` or
    `minecraft:the_end`, a spawn compass spins randomly because the world spawn carries
    `minecraft:overworld`, which differs from `holder_dim`. If `set_default_spawn_position` sets a
    spawn in `minecraft:the_nether`, a spawn compass in `minecraft:the_nether` points to it.
  - When the holder stands directly above or below the target block (`ox = bx + 0.5`,
    `oz = bz + 0.5`, `|by + 0.5 − oy| >= 1`), the 3D squared distance is at least `1.0`. The target
    stays valid, and `atan2(0.0, 0.0) = 0.0` applies in IMD-CMP-004.

Provenance: `source_suggested` (section 10, U3). Kind: semantic. Confidence: medium.

### IMD-CMP-004: Angle toward a valid target

- **Inputs:** a valid target block `(bx, by, bz)`, holder position `(ox, oy, oz)`, holder display
  yaw `yaw_deg`, current `game_time`, and `wobble`.
- **State:** each loaded `minecraft:compass` property instance holds an aim filter (a needle filter
  per IMD-TIME-003) with decay factor `d = 0.8`.
- **Behavior:**
  1. Compute the world azimuth in turns as a float:
     `az = (float)(atan2((bz + 0.5) − oz, (bx + 0.5) − ox) / (double)(2π_f32))`
     where `atan2` runs in double arithmetic and `2π_f32` is `2 · π` rounded to float.
  2. Compute the wrapped display yaw in turns in float arithmetic:
     `yaw_turns = mod_pos(yaw_deg / 360.0, 1.0)`.
  3. Compute the aim target in float arithmetic:
     `aim = 0.5 − (yaw_turns − 0.25)`.
  4. If the holder is the local player and the client world runs normally (CWT-TIM-004):
     - Step the aim filter (`d = 0.8`, `wobble` of this property) toward `aim` at `game_time`
       (IMD-TIME-003). Let `w` be its output.
     - Compute `raw = az + w` in float arithmetic.
  5. Else (the holder is not the local player, or the client world does not run normally):
     - Do not update the aim filter.
     - Compute `raw = 0.5 − (yaw_turns − 0.25 − az)` in float arithmetic.
  6. Return `mod_pos(raw, 1.0)`.
- **Postconditions:**
  - The returned float is in `[0.0, 1.0)`.
  - Relative to `yaw_deg`: `0.0` points ahead, `0.25` points 90 degrees right, `0.5` points
    behind, and `0.75` points 90 degrees left.
  - The aim filter tracks only `aim` and not `az`. Two compass stacks with different targets thus
    share one aim filter while each points to its own target.
  - In `assets/minecraft/items/compass.json` and `recovery_compass.json`, each range dispatch uses
    `scale: 32.0` and 33 entries. Threshold `0.0` and `31.5` map to `_16` (needle up, ahead).
    Threshold `k − 0.5` maps to `_((k + 16) mod 32)` for `k` from `1` to `31`: `7.5` gives `_24`
    (right), `15.5` gives `_00` (down), and `23.5` gives `_08` (left).
  - In `assets/minecraft/items/compass.json`, a `minecraft:condition` model with property
    `minecraft:has_component` and `component: "minecraft:lodestone_tracker"` (IMD-CTX-002) selects
    `target: "lodestone"` when true and `target: "spawn"` when false.

Provenance: `black_box_confirmed` for `assets/minecraft/items/compass.json`,
`recovery_compass.json`, and textures `compass_00`, `compass_08`, `compass_16` and `compass_24`
(client jar). `source_suggested` for the angle math, aim filter, display yaw rule, and frozen-tick
branch (section 10, U3). Kind: semantic. Confidence: medium.

### IMD-CMP-005: Random spin for an invalid target

- **Inputs:** an invalid target (IMD-CMP-003 is false), current `game_time`, draw seed `seed`, and
  `wobble`.
- **State:** each loaded `minecraft:compass` property instance holds a second needle filter (the
  spin filter, IMD-TIME-003) with decay factor `d = 0.8`.
- **Behavior:**
  1. Draw a uniform random float `u` in `[0.0, 1.0)`.
  2. Step the spin filter (`d = 0.8`, `wobble` of this property) toward `u` at `game_time`
     (IMD-TIME-003). Let `w` be its output.
  3. Compute the signed 32-bit modular product `h = (seed · 1327217883)` in 32-bit two's complement
     arithmetic.
  4. Compute `offset = (float)h / 2147483648.0` in float arithmetic. Here `2147483648.0` is `2³¹`
     (the float value of `2³¹ − 1`).
  5. Return `mod_pos(w + offset, 1.0)`.
- **Postconditions:**
  - The returned float is in `[0.0, 1.0)`.
  - Two compass stacks with different draw seeds share one spin filter and show different angles
    separated by a fixed phase offset.
  - Unlike IMD-CMP-004, step 2 does not test whether the client world runs normally. With `wobble`
    equal to `true`, the spin stops when `game_time` does not change. With `wobble` equal to
    `false`, every draw picks a new random angle.

Provenance: `source_suggested` (section 10, U3). Kind: semantic. Confidence: medium.

---

## 6. Context properties and dynamic GUI slot evaluation

### IMD-CTX-001: Select property `minecraft:context_dimension`

- **Inputs:** a select model with `property: "minecraft:context_dimension"`, and an optional world.
- **Behavior:**
  1. The property has no fields of its own.
  2. Each case value in `when` is a dimension identifier (a bare name has the namespace `minecraft`,
     REG-ID-001). An invalid identifier in `when` is a content error of the whole item model file.
     The load does not check that the world has that dimension.
  3. When a client world is present, the property reads the dimension identifier of that world.
     When no client world is present, the property has no value.
  4. When the read identifier equals a case value, the select model draws the item model of that
     case. Else it draws `fallback` (or the missing item model when `fallback` is absent).
- **Postconditions:** in `assets/minecraft/items/clock.json`, `"when": "minecraft:overworld"`
  matches only when the client world dimension is `minecraft:overworld`.

Provenance: `black_box_confirmed` for the usage in `assets/minecraft/items/clock.json` (client
jar). `source_suggested` for absent-world fallback and load rules (section 10, U2). Kind:
semantic. Confidence: medium.

### IMD-CTX-002: Condition property `minecraft:has_component`

- **Inputs:** a condition model with `property: "minecraft:has_component"`, and a stack that is not
  the empty stack.
- **Behavior:**
  1. The field `component` is a required identifier in `minecraft:data_component_type`. An absent
     or unknown `component` is a content error of the whole item model file.
  2. The field `ignore_default` is an optional boolean. Its default value is `false`. A non-boolean
     `ignore_default` is a content error of the whole item model file.
  3. When `ignore_default` is `false`, the condition is true when the stack has an effective
     component of that type (`item-stack.md`, STK-PAT-002).
  4. When `ignore_default` is `true`, the condition is true when the stack patch has an entry for
     that type. That entry is a non-default value or a removal of a prototype component.
- **Postconditions:** in `assets/minecraft/items/compass.json`, `ignore_default` is omitted
  (`false`). A compass with `minecraft:lodestone_tracker` draws `on_true`; a compass without it
  draws `on_false`.

Provenance: `black_box_confirmed` for `assets/minecraft/items/compass.json` and `wolf_armor.json`
(client jar). `source_suggested` for `ignore_default` and content errors (section 10, U3). Kind:
semantic. Confidence: medium.

### IMD-CTX-003: Dynamic item icon evaluation in GUI slots

- **Observer:** a player who watches a clock or a compass in the hotbar, in a menu screen slot, or
  on the cursor stack.
- **Behavior:**
  1. In each frame, the client evaluates the item model of each visible non-empty stack against the
     current world state and holder state. The client must not keep a cached resolved model for a
     slot while the stack stays in that slot.
  2. For hotbar slot `i` (`0` to `8`), the draw passes the local player as holder, the client world
     as world, and draw seed `i + 1`. For the off-hand slot, the draw passes the local player as
     holder, the client world as world, and draw seed `10`.
  3. Each normal slot of a menu screen passes the local player as holder and the client world as
     world. This covers player inventory, menu hotbar, container and creative catalog slots. The
     draw seed is `slot_x + slot_y · container_width` in GUI units.
  4. For the cursor stack of a menu screen, the draw passes the local player as holder, the client
     world as world, and draw seed `0`.
  5. A preview slot (a craft result slot or a recipe-book ghost slot) passes no holder and the
     client world. Because no holder is present, `minecraft:time` and `minecraft:compass` return
     `0.0`.
- **Postconditions:**
  - A clock in the hotbar or in a menu screen follows `minecraft:visual/sun_angle` and `game_time`
    in `minecraft:overworld`, and spins randomly in `minecraft:the_nether` and `minecraft:the_end`.
  - A compass or recovery compass in a hotbar or menu slot follows holder position, display yaw,
    dimension and world spawn in place. It also follows `minecraft:lodestone_tracker` and the last
    death position.
  - Two compasses with invalid targets in different slots show different angles because their draw
    seeds differ.

Provenance: `source_suggested` (section 10, U4). Kind: semantic. Confidence: medium.

---

## 7. Experiments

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

## 8. Known vanilla quirks

None.

---

## 9. Intentional deviations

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

### IMD-DEV-004: `wobble: false` random properties advance on `game_time` ticks

- **Rule:** IMD-TIME-003 item 2 and IMD-CMP-005.
- **Reference:** when `wobble` is `false`, `minecraft:time` with `"source": "random"` and
  `minecraft:compass` with an invalid target draw a new random angle on every frame even when
  `game_time` does not advance.
- **Reason:** the GUI is event-driven so steady frames perform zero work and zero allocations;
  advancing random targets on `game_time` ticks avoids per-frame redraws for properties that no
  vanilla asset uses (`clock.json`, `compass.json` and `recovery_compass.json` all use
  `wobble: true`).
- **Visible to the client:** only for custom resource packs that set `wobble: false` on a random
  time or invalid compass property while `game_time` is frozen.
- **Bug reference:** none.
- **Test:** unit tests in `mcrs_minecraft_item_model` verify `wobble: false` returns the separate
  `time_random` and `compass_random` values; `mcrs_minecraft_gui_slots` verifies frozen ticks hold
  state steady.

### IMD-DEV-005: `set_default_spawn_position` stores `packet.pos` verbatim

- **Rule:** IMD-CMP-002 item 3.
- **Reference:** if a received spawn position lies outside the world border, the reference clamps it
  to the border centre using the `MOTION_BLOCKING` heightmap at `(floor(center_x), floor(center_z))`.
- **Reason:** the client does not yet track `WorldBorder`, so `ClientboundSetDefaultSpawnPosition`
  stores `packet.pos` directly until border state is wired.
- **Visible to the client:** only when a server sends a default spawn position outside the world
  border.
- **Bug reference:** none.
- **Test:** `mcrs_minecraft_client_session` integration tests verify `WorldSpawn` stores the packet
  position verbatim.

---

## 10. Unresolved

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

- **U2: no client run of `minecraft:time`, `minecraft:context_dimension` and
  `minecraft:range_dispatch`.** The runtime rules of IMD-RNG-001 to IMD-TIME-003 and IMD-CTX-001
  come from the reference. To close this point with a vanilla client against a test server:
  1. Hold a `minecraft:clock` in `minecraft:overworld`. Send `set_time` at ticks `6000`, `12000`,
     `18000` and `0` with `rate = 0.0`, wait 40 normal ticks, and record the clock sprite.
  2. Run `/tick freeze` and change `minecraft:overworld` from `6000` to `18000` with no `game_time`
     change. Record whether the clock sprite stays still.
  3. Move the player to `minecraft:the_nether` and `minecraft:the_end`. Record the clock across 20
     normal ticks in each dimension.
  4. Load a test resource pack with `"source": "moon_phase"` and `"wobble": false`. Step
     `minecraft:overworld` by `24000` ticks across all 8 phases and record the models.
- **U3: no client run of `minecraft:compass` and `minecraft:has_component`.** The runtime rules of
  IMD-CMP-001 to IMD-CMP-005 and IMD-CTX-002 come from the reference. To close this point with a
  vanilla client against a test server:
  1. In `minecraft:overworld`, send `set_default_spawn_position` to `(0, 64, 10)` and stand at
     `(0.5, 64.0, 0.5)`. Face yaw `0`, `90`, `180` and `-90`, wait 40 ticks, and record the sprite.
  2. Stand at `(0.5, 64.5, 10.5)` and record the compass across 20 ticks. Move to `(0.5, 66.5,
     10.5)` and record again.
  3. Give a second compass `minecraft:lodestone_tracker` for `(10, 64, 0)` with `tracked: false`.
     Record both compasses together.
  4. Enter `minecraft:the_nether` and record all compasses. Send `set_default_spawn_position` with
     `minecraft:the_nether` and `(0, 64, 10)`, and record the spawn compass again.
  5. Kill and respawn the player in `minecraft:overworld`. Record `minecraft:recovery_compass`
     before and after death.
  6. Run `/tick freeze` and turn yaw by `90` degrees. Record whether the valid compass turns at
     once without wobble.
- **U4: no client run of dynamic GUI slot refresh.** IMD-CTX-003 comes from the reference. To close
  this point with a vanilla client:
  1. Place a clock and a compass in the hotbar. Advance world time and turn yaw with no slot update
     packet, and record the hotbar icons.
  2. Open the inventory screen and a chest screen that hold a clock and a compass. Advance world
     time and send `set_default_spawn_position`, and record the open menu icons.
  3. Place two plain compasses in two slots in `minecraft:the_nether`. Record whether both icons
     show different angles in one frame.
  4. Place clock ingredients in a craft grid at tick `18000`. Record whether the craft result slot
     shows `clock_00`.
