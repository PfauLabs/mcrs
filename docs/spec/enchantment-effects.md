# Enchantment effects: behavioural specification

Version: see `assets/minecraft/version.json`.

This document states what the field `effects` of an enchantment does in play. `registry-fields.md`
states the data shapes (REG-FLD-122, REG-FLD-350 to REG-FLD-392). `loot-conditions.md` states the
result of each condition and of each level-based value. This document does not repeat them.

## 0. Conventions

### 0.1 Terms

- **Enchantment**: an entry of the registry `minecraft:enchantment`.
- **Effect component**: one key of the field `effects` of an enchantment, with its value. The keys
  are the entries of `minecraft:enchantment_effect_component_type`.
- **Conditional effect**: one element of the list of an effect component, with the fields `effect`
  and `requirements` (REG-FLD-352, REG-FLD-353, REG-FLD-354).
- **Value effect**: an effect that changes a number (REG-FLD-356).
- **Level**: the level of an enchantment on a stack (ENCH-LVL-001).
- **Enchanted stack**: the stack that has the enchantment.
- **Slot**: one of the eight equipment slots. In the **slot order**, they are `mainhand`, `offhand`,
  `feet`, `legs`, `chest`, `head`, `body` and `saddle`.
- **Slot group**: a named set of slots (ENCH-SLT-001).
- **Item family**, **equipment family**: an effect component that reads one stack (ENCH-VAL-003), or
  all the equipment of an entity (ENCH-VAL-004).
- **Context**, **parameter**, **key set**: as `loot.md` defines them (LOOT-CTX-010, LOOT-CTX-011).
- **f32**, **f64**, **i32**, **widen**, **narrow**: as `numeric.md`, section 0.1, defines them.
- **Draw**, `F`: as `loot.md` defines them (LOOT-RND-006).
- **Entity tick**: the part of a tick in which the server advances one entity.

### 0.2 Observers

Each rule has these observers, unless the rule states other observers:

- a player, who sees the damage bar of an item, the experience, the speed of a dig or a drop;
- a data pack, which defines an enchantment and sees its result in the world.

### 0.3 Provenance

The labels are those of `registry.md`, section 0.3. The kinds are those of `docs/spec/README.md`.

### 0.4 Artefacts cited

- The data pack of the client jar: `data/minecraft/enchantment/`.
- `assets/mcrs/reports/registries.json`: the entries of `minecraft:enchantment_effect_component_type`.

### 0.5 ID prefixes

| Prefix | Subject |
|--------|---------|
| `ENCH-CMP` | the effect components |
| `ENCH-LVL` | the level |
| `ENCH-VAL` | the value effects and their combination |
| `ENCH-SLT` | the slot groups and the match with a slot |
| `ENCH-CND` | the conditions and their contexts |
| `ENCH-DMG` | the damage of an item |
| `ENCH-XP` | the experience of a block |
| `ENCH-ATT` | the attribute effects |
| `ENCH-MRK` | the marker effects |
| `ENCH-RND` | the random draws |
| `ENCH-DEV` | the intentional deviations |

### 0.6 Scope

In scope: the rules that each effect component shares, and the points of play of these effect
components: `item_damage`, `block_experience`, `attributes`, `prevent_equipment_drop` and
`prevent_armor_change`. Section 7 lists the effect components that are out of scope.

Out of scope: the enchanting table, the anvil, the tooltip (`client-tooltip.md`), and an enchantment
that a loot table reads by its id (LOOT-CND-004, LOOT-CND-010). Fortune and Looting have no effect
component for the drops of a block. The loot tables read their levels.

## 1. Effect components

**ENCH-CMP-001** (`source_suggested`, semantic, confidence medium). An enchantment has an effect in
play only through its effect components, and through each loot table that reads its id. An absent
effect component has no effect. An empty list has the same result as an absent effect component.

REG-FLD-351 states the value of each key. This table states which kind of rule applies to a key:

| Value | Effect components | Rules |
|-------|-------------------|-------|
| a list of conditional effects with a value effect | `damage_protection`, `damage`, `smash_damage_per_fallen_block`, `knockback`, `armor_effectiveness`, `item_damage`, `equipment_drops`, `ammo_use`, `projectile_piercing`, `projectile_spread`, `projectile_count`, `trident_return_acceleration`, `fishing_time_reduction`, `fishing_luck_bonus`, `block_experience`, `mob_experience`, `repair_with_xp` | ENCH-VAL-001 to ENCH-VAL-005, ENCH-CND-001 |
| one value effect without conditions | `crossbow_charge_time`, `trident_spin_attack_strength` | ENCH-VAL-001 to ENCH-VAL-003, ENCH-VAL-005 |
| a list of conditional effects with an action | `damage_immunity`, `post_attack`, `post_piercing_attack`, `hit_block`, `location_changed`, `tick`, `projectile_spawned` | ENCH-VAL-003 to ENCH-VAL-005, ENCH-CND-001 |
| a list of attribute effects without conditions | `attributes` | section 5.3 |
| a marker, the value `{}` | `prevent_equipment_drop`, `prevent_armor_change` | section 5.4 |
| a list of sounds without conditions | `crossbow_charging_sounds`, `trident_sound` | section 7 |

Experiment: ENCH-E1 and ENCH-E4.

## 2. Levels and values

**ENCH-LVL-001** (`source_suggested`, semantic, confidence medium). The level of an enchantment on a
stack is its value in the effective component `minecraft:enchantments` (STK-PAT-002 and STK-SHP-015
of `item-stack.md`). These statements apply:

- The component `minecraft:stored_enchantments` gives no effect in play. Thus an enchanted book has
  no effect in a hand.
- The field `max_level` does not limit the level in play. A stack from `/give` with the level 10 has
  the effect of the level 10.
- The fields `supported_items` and `exclusive_set` do not limit the effect in play.
- The count of the stack does not change the effect.

Experiment: ENCH-E3 and ENCH-E6.

**ENCH-LVL-002** (`source_suggested`, semantic, confidence medium). LOOT-NUM-021 of
`loot-conditions.md` states the f32 result of each kind of level-based value. Each level-based value
of a conditional effect uses the level of the enchantment of that effect. For example, at the
levels 1, 2 and 5:

| Level-based value | 1 | 2 | 5 |
|-------------------|---|---|---|
| `7.0` | 7 | 7 | 7 |
| `linear`, `base` 4, `per_level_above_first` 4 | 4 | 8 | 20 |
| `levels_squared`, `added` 1 | 2 | 5 | 26 |
| `clamped`, `min` 0, `max` 10, with the `linear` value above | 4 | 8 | 10 |
| `fraction`, `numerator` `linear` 1 and 1, `denominator` `linear` 2 and 1 | 1/2 | 2/3 | 5/6 |
| `exponent`, `base` 2, `power` `linear` 1 and 1 | 2 | 4 | 32 |
| `lookup`, `values` `[3, 9]`, `fallback` 1 | 3 | 9 | 1 |

Experiment: ENCH-E1.

**ENCH-VAL-001** (`source_suggested`, semantic, confidence medium). A value effect changes an input
`v` at a level `L`. The input and the result are f32. Each field is a level-based value at `L`
(LOOT-NUM-021). Each step is in f32, unless the row states otherwise.

| Type | Result | Draws |
|------|--------|-------|
| `add` | `v + value` | none |
| `multiply` | `v × factor` | none |
| `set` | `value` | none |
| `exponential` | the f32 narrow of the f64 product of `v` and the f64 power `base` to `exponent`. Each operand is the f64 widen of its f32 value. | none |
| `all_of` | each effect of `effects`, in the order of the list, each on the result of the one before | the draws of each effect, in that order |
| `remove_binomial` | `v − k`, with `k` from ENCH-VAL-002 | ENCH-VAL-002 |

An `all_of` with an empty list gives `v`. No step limits the result to a range or converts it to an
integer.

Experiment: ENCH-E1.

**ENCH-VAL-002** (`source_suggested`, semantic, confidence medium). The effect `remove_binomial`
removes each unit of its input with the chance `chance`. Let `n` be `v`, and let `p` be the value of
`chance` at `L`. The number `k` of removed units is:

- When `n ≤ 128`, or `n × p < 20`, or `n × (1 − p) < 20`: take one `F` for each integer `i` with
  `0 ≤ i < n`. `k` is the number of draws with `F < p`. For `n ≤ 0`, take no draw, and `k` is 0.
- Otherwise: let `m = floor(n × p)` and `s = sqrt(n × p × (1 − p))`. The products are in f32, and
  `floor`, `sqrt` and the steps below are in f64. Let `G` be one draw of the standard normal
  distribution. `k` is `m + G × s`, rounded to the nearest integer, with a half rounded toward
  positive infinity. Then limit `k` to the range from 0 to `n` converted to an i32 toward zero.

A `p` of 0 or less removes nothing, and a `p` of 1 or more removes each unit in the first case. An
input that is not an integer keeps its fraction: 2.5 has three draws. `G` is not a kind of
LOOT-RND-006.

Experiment: ENCH-E2.

**ENCH-VAL-003** (`source_suggested`, semantic, confidence medium). An item family reads one stack.
The item families are:

- with a value effect: `item_damage`, `block_experience`, `ammo_use`, `projectile_piercing`,
  `repair_with_xp`, `damage`, `smash_damage_per_fallen_block`, `knockback`, `armor_effectiveness`,
  `projectile_count`, `projectile_spread`, `trident_return_acceleration`, `fishing_time_reduction`,
  `fishing_luck_bonus`, `crossbow_charge_time` and `trident_spin_attack_strength`;
- with an action: `hit_block`, `projectile_spawned`, `post_piercing_attack`, and `post_attack` on the
  attacker.

The evaluation takes these steps:

1. For a value effect, set `v` to the input as an f32 value.
2. Take each enchantment of the stack that has the effect component.
3. For each enchantment, take each conditional effect in the order of the list.
4. Test the `requirements` of that conditional effect (ENCH-CND-001).
5. When they pass, apply the action, or set `v` to the result of the value effect at the level of the
   enchantment.

One `v` goes through all the enchantments. Thus the result of one enchantment is the input of the
next one, and no step adds separate bonuses. The rule of the point of play states how `v` becomes an
integer. The empty stack keeps the input. `crossbow_charge_time` and `trident_spin_attack_strength`
hold one value effect without `requirements`, which always applies.

The field `slots` has no effect on these steps, except in these cases:

- `post_piercing_attack` applies only when the enchantment matches the slot `mainhand`
  (ENCH-SLT-002).
- `post_attack` on the attacker reads the stack of the weapon. When the attacker is a living entity,
  the enchantment must match the slot `mainhand`.
- When the attacker is absent or is not a living entity, only a thrown trident evaluates `post_attack`
  on the attacker. Then `slots` has no effect. An example is a trident that hits after its thrower
  left the game.

Experiment: ENCH-E1, ENCH-E3 and ENCH-E5.

**ENCH-VAL-004** (`source_suggested`, semantic, confidence medium). An equipment family reads all the
stacks that an entity wears or holds. The equipment families are `damage_protection`,
`damage_immunity`, `mob_experience`, `equipment_drops`, `tick`, `location_changed`, `attributes`, and
`post_attack` on the victim. The evaluation takes these steps:

1. Take each slot in the slot order.
2. For the stack of that slot, take each enchantment that matches the slot (ENCH-SLT-002) and has the
   effect component.
3. For each such enchantment, take each conditional effect in the order of the list. Test its
   `requirements`, and apply its effect when they pass.

The entity is the victim of the damage, except in these cases. `mob_experience` reads the equipment of
the killer. `equipment_drops` reads the equipment of the victim and of the killer. `tick`,
`location_changed` and `attributes` read the equipment of the entity itself. `attributes` has its own
rules (section 5.3).

For `equipment_drops`, the killer is the causing entity of the damage source. These statements apply:

- The steps occur two times. The first time reads the equipment of the victim, and takes only the
  effects with `enchanted` `victim`. The second time reads the equipment of the killer, and takes only
  the effects with `enchanted` `attacker`.
- One `v` goes through both times.
- The parameter `this_entity` is the victim both times.
- When the killer is absent or is not a living entity, the second time does not occur.

The label of the statements about `equipment_drops` is `design`. See ENCH-DEV-003.

The evaluation of `damage_immunity` stops at the first conditional effect whose `requirements` pass.

For a value effect, one `v` goes through all the slots. Thus equal enchantments on two stacks both count. For example,
`multiply` on the boots applies before `set` on the helmet.

Experiment: ENCH-E5.

**ENCH-VAL-005** (`design`, unspecified). The order of the enchantments inside one stack is
unspecified. The reference uses an order that no document or data states. The order changes a result only when two enchantments of the stack
have the same effect component. Two such effects that only add give the same result in each order,
except for the f32 round. A parity test uses at most one enchantment with the effect component on
each stack.

## 3. Slots

**ENCH-SLT-001** (`source_suggested`, semantic, confidence medium). The strings of the field `slots`
(REG-FLD-350) are the names of the slot groups. The table states the slots of each slot group:

| Slot group | Slots |
|------------|-------|
| `any` | all eight slots |
| `mainhand` | `mainhand` |
| `offhand` | `offhand` |
| `hand` | `mainhand`, `offhand` |
| `feet` | `feet` |
| `legs` | `legs` |
| `chest` | `chest` |
| `head` | `head` |
| `armor` | `feet`, `legs`, `chest`, `head`, `body` |
| `body` | `body` |
| `saddle` | `saddle` |

The slot group `armor` contains the slot `body`. Thus an armor enchantment also has its effect on
the body armor of an animal. It does not contain `saddle`.

Experiment: ENCH-E6.

**ENCH-SLT-002** (`source_suggested`, semantic, confidence medium). An enchantment matches a slot when
at least one slot group of its field `slots` contains that slot. An enchantment with an empty list
matches no slot. The match uses the slot in which the stack is. It does not use the component
`minecraft:equippable` of the stack. For example, a helmet with Respiration has no effect in the main
hand.

Experiment: ENCH-E6.

## 4. Conditions

**ENCH-CND-001** (`source_suggested`, semantic, confidence medium). The server tests `requirements`
at each use of the conditional effect, immediately before the effect applies. An absent
`requirements` passes. These statements apply:

- The result is not kept for a later use.
- An effect that applied before in the same evaluation does not change the context. The input `v` is
  not a parameter.
- When `requirements` fails, the effect does nothing. The evaluation continues with the next
  conditional effect.
- `requirements` tests one conditional effect. It does not stop the other effects of the enchantment.

Experiment: ENCH-E4.

**ENCH-CND-002** (`source_suggested`, semantic, confidence medium). Each enchantment of an evaluation
has its own context, because the context holds its level. The key set comes from the effect
component (REG-FLD-351). The table states the value of each parameter:

| Key set | Parameter | Value |
|---------|-----------|-------|
| each | `enchantment_level` | the level of the enchantment |
| `enchanted_item` | `tool` | the enchanted stack for `item_damage`, `block_experience` and `repair_with_xp`; the stack of the ammunition for `ammo_use` and `projectile_piercing` |
| `enchanted_damage` | `this_entity` | the entity that takes the damage |
| `enchanted_damage` | `origin` | the position of that entity |
| `enchanted_damage` | `damage_source` | the damage source |
| `enchanted_damage` | `attacking_entity`, `direct_attacking_entity` | the causing entity and the direct entity of the damage source; each is absent when the damage source has none |
| `enchanted_entity`, `enchanted_location`, `hit_block` | `this_entity`, `origin` | the entity and the position that the point of play states |
| `enchanted_location` | `enchantment_active` | true when the effects of the enchantment were active before this evaluation |
| `hit_block` | `block_state` | the state of the block |

A context has no other parameter, no luck and no random sequence. The dimension of the evaluation is
the dimension of the entity or of the block.

Experiment: ENCH-E4.

**ENCH-CND-003** (`design`, semantic). Each part of `requirements` can read only the parameters that
the key set of its effect component allows (LOOT-CTX-011 of `loot.md`). A part that reads another
parameter is a fault: the entry of the enchantment fails to decode, and the load fails
(REG-ERR-001). These statements apply:

- A part is a condition or a number provider, at each depth. The check includes the provider in the
  field `chance` of `random_chance`.
- Section 1 of `loot-conditions.md` states the parameters that each condition reads.
  `entity_properties` and `entity_scores` read the parameter of their field `entity`.
- An optional parameter of the key set is allowed. When it is absent in play, the rule of the
  condition states the result.
- `survives_explosion` and `table_bonus` are faults in a key set without `explosion_radius` or
  `tool`, although they have a result without the parameter.
- An empty list `inputs` (REG-FLD-729) is a fault.

For example, `match_tool` in `item_damage` loads, and `match_tool` in `damage` refuses the load. Each
entry of the vanilla data pack passes the check.

Reason: such a condition always gives the same result, and thus the author made an error. The owner
decided in issue #72 that each loot problem at the load refuses the load. LOOT-CTX-013 and
LOOT-CTX-016 state the same choice for the loot tables. See ENCH-DEV-001 and ENCH-DEV-002.

## 5. Points of play

### 5.1 The damage of an item

**ENCH-DMG-001** (`source_suggested`, semantic, confidence medium). The effect component
`item_damage` changes the amount of damage that a stack takes. `a` is the amount, an i32. Before the
stack takes the amount, do these steps:

1. When the stack cannot take damage (STK-DMG-001 of `item-stack.md`), stop. The stack does not change.
2. When the holder is a player in creative mode, stop. The stack does not change.
3. When `a` is more than 0, evaluate `item_damage` of the stack with the input `a` (ENCH-VAL-003).
   Convert the result to an i32 toward zero. This is the new `a`.
4. Apply `a` to the stack (STK-DMG-005).

These statements apply:

- When `a` is 0 or less at step 3, the enchantments do not change it.
- When step 3 gives 0, the stack does not change. A negative result decreases the damage value.
- A NaN gives 0. A result out of the range of an i32 gives the nearest limit of that range.
- The operation that never breaks a stack (STK-DMG-007) does the same steps 1 to 3.
- When no player holds the stack, steps 1, 3 and 4 apply. Examples are the armor of a mob and a stack in
  a dispenser.

Experiment: ENCH-E3.

**ENCH-DMG-002** (`source_suggested`, semantic, confidence medium). The rule applies to the stack that
takes the damage, wherever the stack is. The field `slots` has no effect. For example, an enchantment
with `slots` `["head"]` changes the damage of a pickaxe in the main hand. Another stack of the entity
does not change the damage of this stack.

Experiment: ENCH-E3.

**ENCH-DMG-003** (`source_suggested`, semantic, confidence medium). In the vanilla data pack, only
`unbreaking` has `item_damage`. It has two conditional effects with `remove_binomial`, and a stack
passes the `requirements` of exactly one. Each point of damage stays with this chance at the level
`n`:

| Stack | Chance that a point stays | Level 1 | Level 2 | Level 3 |
|-------|---------------------------|---------|---------|---------|
| in `#minecraft:enchantable/armor` | `1 − 2n / (5n + 5)` | 0.8 | 11/15 | 0.7 |
| each other stack | `1 / (n + 1)` | 1/2 | 1/3 | 1/4 |

The points of one amount are independent. The second row is the chance of BRK-DMG-003 of
`block-breaking.md`. These chances come from the data. A data pack that replaces the entry changes
them.

Experiment: ENCH-E3.

### 5.2 The experience of a block

**ENCH-XP-001** (`source_suggested`, semantic, confidence medium). The effect component
`block_experience` changes the experience of a broken block. BDR-XP-001 of `block-drops.md` states
which removal pays experience and which stack is the tool. BDR-XP-002 states the steps: the amount of
the block is the input of ENCH-VAL-003, and the result becomes an i32 toward zero. The enchanted
stack is the tool, and the field `slots` has no effect.

In the vanilla data pack, only `silk_touch` has `block_experience`. Its effect is `set` with the value
0, without `requirements`. Thus a block that Silk Touch breaks gives no experience. The amount of a
spawner does not pass through the enchantments, so Silk Touch does not remove it.

Experiment: experiment E9 of `block-drops.md`, and ENCH-E1.

### 5.3 Attribute effects

**ENCH-ATT-001** (`source_suggested`, semantic, confidence medium). The effect component `attributes`
gives attribute modifiers to a living entity while the enchanted stack is in a slot that the
enchantment matches (ENCH-SLT-002). For each such slot, each element of the list is one modifier:

| Part | Value |
|------|-------|
| attribute | the field `attribute` |
| identifier | the field `id`, then `/`, then the name of the slot |
| amount | the f64 widen of the level-based value `amount` at the level |
| operation | the field `operation` |
| kind | transient (ATR-INS-005 of `attributes.md`) |

The name in the identifier is the name of the slot, not of the slot group. For example, Blast
Protection on the boots and on the helmet gives the identifiers
`minecraft:enchantment.blast_protection/feet` and `minecraft:enchantment.blast_protection/head`. Thus
the modifiers of two stacks both count. The client receives the identifier in `update_attributes`
(ATR-NET-003).

The effect has no `requirements`. An entity without the attribute gets no modifier (ATR-SRC-001).

Experiment: ENCH-E6.

**ENCH-ATT-002** (`source_suggested`, semantic, confidence medium). In each entity tick, the server
compares the stack of each slot with the stack of the tick before. PLD-EQP-004 of `player-death.md`
states when a slot is changed. For the changed slots, do these steps:

1. For each changed slot, remove each modifier that the old stack gave for that slot.
2. For each changed slot in the slot order, set each modifier of the new stack for that slot. Skip a
   stack that is broken (STK-DMG-004).

These statements apply:

- A new entity, a loaded entity and a respawned player start with eight empty old stacks. Thus the
  first tick sets each modifier of the equipment. No save holds these modifiers.
- A change of the level on the stack is a change of the stack. The new amount applies in the same step.
- A change of the selected hotbar slot changes the slot `mainhand`.
- The removal finds the modifier by the attribute and the identifier.

The time of the steps inside the entity tick is unspecified. The bound is: before the
`update_attributes` of the same tick, so that the client receives the change in that tick.

Experiment: ENCH-E6.

**ENCH-ATT-003** (`source_suggested`, semantic, confidence medium). When an equipped stack breaks
(STK-DMG-006), its modifiers leave at once. The entity does not keep them until the next comparison.

Experiment: ENCH-E6.

**ENCH-ATT-004** (`source_suggested`, semantic, confidence medium). The component
`minecraft:attribute_modifiers` of the same stack gives its modifiers at the same time as the
enchantments, and before them. When two modifiers of one stack have the same attribute and the same
identifier, the last one stays. In one list `attributes`, the last element stays. Between two
enchantments of one stack, the result is unspecified (ENCH-VAL-005).

Experiment: ENCH-E6.

**ENCH-ATT-005** (`source_suggested_black_box_confirmed`, semantic, confidence high). These
enchantments of the vanilla data pack have `attributes`. Each identifier is
`minecraft:enchantment.<name>` before the slot. `L` is the level.

| Name | `slots` | Attribute | Amount | Operation |
|------|---------|-----------|--------|-----------|
| `aqua_affinity` | `head` | `submerged_mining_speed` | `4 × L` | `add_multiplied_total` |
| `blast_protection` | `armor` | `explosion_knockback_resistance` | `0.15 × L` | `add_value` |
| `depth_strider` | `feet` | `water_movement_efficiency` | `0.33333334 × L` | `add_value` |
| `efficiency` | `mainhand` | `mining_efficiency` | `L × L + 1` | `add_value` |
| `fire_protection` | `armor` | `burning_time` | `−0.15 × L` | `add_multiplied_base` |
| `respiration` | `head` | `oxygen_bonus` | `L` | `add_value` |
| `sweeping_edge` | `mainhand` | `sweeping_damage_ratio` | `L / (L + 1)` | `add_value` |
| `swift_sneak` | `legs` | `sneaking_speed` | `0.15 × L` | `add_value` |

Artefact: the entries of `data/minecraft/enchantment/` in the client jar. The column "Amount" is a
short form of the level-based value. LOOT-NUM-021 states the exact f32 result. The table is an example,
because the modifiers come from the loaded data.

### 5.4 Marker effects

**ENCH-MRK-001** (`source_suggested`, semantic, confidence medium). A stack has a marker effect when
the effective component `minecraft:enchantments` of the stack has an enchantment whose `effects` has
the key of the marker. The level, the field `slots` and the slot of the stack have no effect on this
test. The component `minecraft:stored_enchantments` has no effect.

Experiment: ENCH-E7.

**ENCH-MRK-002** (`source_suggested`, semantic, confidence medium). A stack with
`prevent_equipment_drop` makes no item entity when its holder dies. In the vanilla data pack, only
`vanishing_curse` has this marker. It applies in these cases:

| Case | Result |
|------|--------|
| a player dies and `keep_inventory` is false | the stack is deleted (PLD-DRP-002 of `player-death.md`) |
| a mob dies | the stack in a slot of the mob does not drop, also when its drop chance is 1 or more |
| an armor stand breaks | the stack in a slot of the armor stand does not drop |
| an allay dies | the stack of its main hand does not drop |
| an animal with an inventory dies, for example a donkey with a chest | the stack in the inventory does not drop |

The marker has no effect on each other drop. For example, a player can throw the stack, and a
broken chest drops it.

Experiment: ENCH-E7.

**ENCH-MRK-003** (`source_suggested`, semantic, confidence medium). A stack with
`prevent_armor_change` stays in its slot, except in the last case of the table. In the vanilla data pack, only `binding_curse` has this
marker. It applies in these cases:

| Case | Result |
|------|--------|
| a player takes the stack from an armor slot of the inventory | refused, unless the player is in creative mode (INV-SLT-004 of `inventory.md`) |
| a player uses an equippable item, and its slot holds the stack | the two stacks do not change places, unless the player is in creative mode |
| a player uses shears on a mob that wears the stack | the shears do not remove the stack, unless the player is in creative mode |
| a mob finds a better armor item on the ground | the mob keeps the stack. A piglin does this for each slot. |
| a zombie villager becomes a villager | the stack does not drop, and the villager does not wear it. The stack is in the inventory of the villager, the field `Inventory` of its save data. |

The marker has no effect on the death of the holder, on `/item`, on `/clear` and on the break of the
stack.

Experiment: ENCH-E7.

## 6. Random draws

**ENCH-RND-001** (`source_suggested`, semantic, confidence medium). An evaluation takes a draw only
from a condition or from a value effect `remove_binomial`. Section 1 of `loot-conditions.md` states
the draws of each condition. This table states which points of play of section 5 can take a draw:

| Rule | Draws |
|------|-------|
| ENCH-DMG-001 | those of `requirements` and of the value effects; none when step 1 or 2 stops, or when `a` is 0 or less |
| ENCH-DMG-003 | `a` draws of `F` for a stack with Unbreaking, in the first case of ENCH-VAL-002; none from its `requirements` |
| ENCH-XP-001 | the amount of the block, then those of `requirements` and of the value effects; Silk Touch adds none |
| ENCH-ATT-001 to ENCH-ATT-004 | none |
| ENCH-MRK-001 to ENCH-MRK-003 | none |

Experiment: ENCH-E2 and ENCH-E3.

**ENCH-RND-002** (`source_suggested`, semantic, confidence medium). The draws have this order:

1. the draws of the input, for example the amount of a block;
2. for each slot, each enchantment and each conditional effect, in the order of ENCH-VAL-003 and
   ENCH-VAL-004:
   1. the draws of `requirements`, also when it then fails;
   2. the draws of the effect, only when `requirements` passes.

A conditional effect finishes its draws before the next one starts. In `all_of`, each effect finishes
its draws before the next one. The observer of this order is a user of the library who gives the
generator.

Experiment: ENCH-E2 and ENCH-E4.

**ENCH-RND-003** (`design`, unspecified). The server can select the generator for a point of play. The
draws must be independent of each other and of the draws of other stacks. A parity test compares only
the distribution of the result, never the sequence. Reason: the reference takes the draws from a
generator that other parts of the dimension share, and thus no player can predict them.

## 7. Not specified yet

The points of play of these effect components have no rule:

- damage: `damage_protection`, `damage_immunity`, `damage`, `smash_damage_per_fallen_block`,
  `knockback`, `armor_effectiveness`;
- actions: `post_attack`, `post_piercing_attack`, `hit_block`, `tick`, `location_changed`;
- drops and experience: `equipment_drops`, `mob_experience`, `repair_with_xp`;
- projectiles: `ammo_use`, `projectile_piercing`, `projectile_spawned`, `projectile_spread`,
  `projectile_count`;
- fishing: `fishing_time_reduction`, `fishing_luck_bonus`;
- the trident and the crossbow: `trident_return_acceleration`, `trident_sound`,
  `trident_spin_attack_strength`, `crossbow_charge_time`, `crossbow_charging_sounds`.

The results of the entity effects (REG-FLD-364) and of the location-based effects (REG-FLD-365) have
no rule either. This includes the type `attribute` of `location_changed`, which `soul_speed` uses.

## 8. Experiments

Each experiment runs on the vanilla server with a data pack `example`. Each enchantment of the data
pack has `slots` `["any"]`, `max_level` 10 and all items as `supported_items`, unless a step states
otherwise. `/give` or `/item` puts the enchantment on a stack.

| Id | Steps | Rules |
|----|-------|-------|
| ENCH-E1 | Add `example:val` with `block_experience`: `set` 5, `exponential` with `base` 2 and `exponent` 3, then `all_of` with `add` 1 and `multiply` 0.5. Break `iron_ore` in survival mode with a netherite pickaxe that has it. Sum the orb values. Expected: 20. Repeat with one `set` for each row of ENCH-LVL-002, at the levels 1, 2 and 5. Expected: the integer part of the table value. | ENCH-CMP-001, ENCH-LVL-002, ENCH-VAL-001, ENCH-VAL-003, ENCH-XP-001 |
| ENCH-E2 | Add `example:bin` with `item_damage`: `add` 999, then `remove_binomial` with `chance` 0.5. Break 200 `stone` blocks, each with a new netherite pickaxe. Read the component `minecraft:damage` after each break. Expected: a mean of 500 and a standard deviation near 15.8. Repeat with `add` 99. Expected: a mean of 50 and a standard deviation near 5. | ENCH-VAL-002, ENCH-RND-001, ENCH-RND-002 |
| ENCH-E3 | Break 1000 `stone` blocks in survival mode with a netherite pickaxe with Unbreaking 3. Expected: a damage value near 250. Repeat with Unbreaking 10. Expected: near 91. Wear a netherite helmet with Unbreaking 3, and take mob attacks for 1000 points of armor damage. Expected: near 700. Add `example:dmg` with `slots` `["head"]` and `item_damage`. Break one block with a pickaxe with the damage value 10, for each of these effects: `set` 5, `set` 0, `set` -3, `add` 0.9. Expected: 15, 10, 7, 11. Repeat in creative mode. Expected: 10 each time. | ENCH-LVL-001, ENCH-VAL-003, ENCH-DMG-001, ENCH-DMG-002, ENCH-DMG-003, ENCH-RND-001 |
| ENCH-E4 | Add `example:cnd` with `block_experience`: `set` 8, then `set` 4 with the `requirements` `random_chance`. Its `chance` is `enchantment_level` with a `linear` amount, `base` 0 and `per_level_above_first` 1. Break `iron_ore` 50 times at each level. Expected: 8 at level 1, and 4 at level 2. Replace the `requirements` by `match_tool` for `minecraft:iron_pickaxe`. Expected: 4 with an iron pickaxe, and 8 with a diamond pickaxe. Put this effect before the `set` 8. Expected: 8 for both. | ENCH-CMP-001, ENCH-CND-001, ENCH-CND-002, ENCH-RND-002 |
| ENCH-E5 | Add `example:set` with `mob_experience` `set` 10, and `example:mul` with `mob_experience` `multiply` 3. Wear boots with `example:mul` and a helmet with `example:set`. Kill an adult pig. Sum the orb values. Expected: 10. Exchange the enchantments of the two items. Expected: 30. Add `example:drop` with `equipment_drops`: `enchanted` `victim` and `set` 1. Give a zombie an iron helmet with the drop chance 0.0001. Kill the zombie with a sword that has `example:drop` with `enchanted` `attacker`. Expected: the helmet drops. Add `example:hit` with `slots` `["head"]` and `hit_block`: `change_item_damage` with `amount` 1. Start to break `stone` with a pickaxe that has it. Expected: the damage value increases by 1. Replace `hit_block` by `post_attack` with `enchanted` `attacker` and `affected` `victim`. Hit a cow with a stick that has it, `max_damage` 100 and `damage` 0. Expected: the damage value stays 0. Summon a `trident` without an owner above a cow. Put the same enchantment on the stack in its field `item`. Expected: the damage value of that stack is 1 after the hit. | ENCH-VAL-003, ENCH-VAL-004 |
| ENCH-E6 | Add one enchantment for each slot group. Its `attributes` adds 2 to `minecraft:max_health` with the id `example:hp`. Put a stack with it in each slot of a zombie, of a wolf and of a horse with `/item`. Use an item that the slot accepts. Read `example:hp/<slot>` with `/attribute` after one tick. Expected: a value only for the slots of ENCH-SLT-001. Change the level. Remove the stack. Set its damage value to the maximum damage. Break it with damage. Expected: the modifier changes, leaves, is absent and leaves. Hold a pickaxe with Efficiency 5. Expected: 26 for `minecraft:enchantment.efficiency/mainhand`. Hold an enchanted book with Efficiency 5. Expected: no modifier. Add a second element with the same id and the amount 4. Expected: 4. | ENCH-LVL-001, ENCH-SLT-001, ENCH-SLT-002, ENCH-ATT-001, ENCH-ATT-002, ENCH-ATT-003, ENCH-ATT-004 |
| ENCH-E7 | Put `vanishing_curse` on a stack for each case of ENCH-MRK-002, and set the drop chance of the mob to 2. Kill each holder. Expected: no item entity for the stack. Put `binding_curse` on a stack for each case of ENCH-MRK-003. Do the action in survival mode, and then in creative mode. Expected: the results of the table. Repeat with the enchantment in `minecraft:stored_enchantments`. Expected: no effect. | ENCH-MRK-001, ENCH-MRK-002, ENCH-MRK-003 |

## 9. Intentional deviations

**ENCH-DEV-001.**

- **Rule**: ENCH-CND-003.
- **Reference**: a condition that reads a parameter out of the key set loads without a message. In
  play, it always gives the same result, which is a failure for most condition types. A number
  provider that reads such a parameter refuses the load, except in the field `chance` of
  `random_chance`. There it loads. An empty list `inputs` loads without a message.
- **Reason**: the reference checks one part of `requirements` and ignores another part. The author of a
  data pack expects one result for one kind of error.
- **Visible to the client**: no. The author of the data pack sees a load fault.
- **Bug reference**: none.
- **Test**: a differential test does not load such an entry on the vanilla server.

**ENCH-DEV-002.**

- **Rule**: ENCH-CND-003, with the key set `enchanted_entity` of `post_piercing_attack` in REG-FLD-351.
- **Reference**: the load checks the `requirements` of `post_piercing_attack` against
  `enchanted_damage`. In play, the context has no `damage_source`, no `attacking_entity` and no
  `direct_attacking_entity`. Thus a condition that reads one of them loads, and always gives the same
  result in play.
- **Reason**: the load must accept only the parameters that the context has.
- **Visible to the client**: no. The author of the data pack sees a load fault.
- **Bug reference**: none.
- **Test**: a differential test does not load such an entry on the vanilla server.

**ENCH-DEV-003.**

- **Rule**: ENCH-VAL-004 and ENCH-CND-002, for `equipment_drops`.
- **Reference**: an effect with `enchanted` `victim` reads the equipment of the killer, and the
  equipment of the victim has no effect. The parameter `this_entity` is the killer. No effect applies
  when the killer is absent or is not a living entity.
- **Reason**: the value `victim` names the entity that dies. The reference reads another entity by
  accident. In the vanilla data pack, only `looting` has `equipment_drops`. Its effect has `enchanted`
  `attacker` and `requirements` on the attacker, so both behaviours give the same result.
- **Visible to the client**: no. The author of a data pack sees a different drop chance.
- **Bug reference**: none.
- **Test**: a differential test does not use `equipment_drops` with `enchanted` `victim`, or with
  `requirements` that read `this_entity` or `origin`.

## 10. Unresolved

None.
