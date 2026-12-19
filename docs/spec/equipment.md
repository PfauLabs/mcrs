# The equipment of a living entity

Version: see `assets/minecraft/version.json`.

This document states the equipment slots of a living entity and the slot for a stack. It also
states what the server does when the stack of an equipment slot changes: the equip sound and the
game events. It does not prescribe an architecture.

## 0. Conventions

- **Living entity**: a player, a mob or an armor stand.
- **Equipment slot**: one of `mainhand`, `offhand`, `feet`, `legs`, `chest`, `head`, `body` and
  `saddle` (`item-stack.md`, STK-SHP-028). For a player, each equipment slot is a place of the
  inventory (`player-death.md`, PLD-EQP-002).
- **Armor slot**: `feet`, `legs`, `chest` or `head`.
- **Slot of a component**: the field `slot` of the component `equippable` of a stack.
- **Equipment write**: a write that a cause makes through an equipment slot of a living entity,
  and that the entity accepts. The document of each cause states which of its writes are
  equipment writes. `command-item.md`, CMD-ITEM-023, states them for the command `item`.
- **Old stack**, **new stack**: the stack of the slot before and after an equipment write.
- **Same item and components**: as `item-stack.md`, STK-EQ-001, states it. The count has no part
  in it.
- **Game event**: an event that the server sends from a position in the world to the listeners
  near it, for example a sculk sensor. The game events `equip` and `unequip` are entries of the
  registry `minecraft:game_event`.
- **In range**: as for each other sound that the server plays at a position with the volume 1.
- Provenance labels: `registry.md`, section 0.3. Kinds: `README.md`, section "Semantics, not
  accidents". ID prefix: `EQP`. The experiments are in section 4.
- The trace `tools/mcrs_minecraft_probe/traces/item_effects.json` is the record of experiment
  EQP-E1. A step name in a provenance line names a step of that trace. The text "CMD-ITEM-E1" in a
  provenance line names the trace of that experiment of `command-item.md`.

## 1. Scope

This document states the slots, the slot for a stack, the equip sound and the game events of an
equipment write. These are out of scope:

- the packet `set_equipment` that the players who track the entity receive (`player-death.md`,
  section 10);
- the model of a worn item on the client (`client-entities.md`, CENTS-EQUIP-001);
- the effects of a worn item, for example its attribute modifiers or its damage on hurt;
- the reaction of the brain or the goals of a mob to a new stack.

---

## 2. Slots

### EQP-SLT-001: The slots that an entity can use

- **Behavior:** each living entity can use each equipment slot, except as this table states:

| Entity | `body` | `saddle` | Other slots |
|--------|--------|----------|-------------|
| an armor stand | no | no | yes, except a slot that its `DisabledSlots` disables |
| a pig, a strider | yes | when it is alive and not a baby | yes |
| a donkey, a mule, a camel, a camel husk | yes | when it is alive, not a baby and tamed. A camel and a camel husk are always tamed. | yes |
| a horse, a skeleton horse, a zombie horse, a llama, a trader llama | yes | yes | yes |
| a nautilus, a zombie nautilus | when it is alive, not a baby and tamed | when it is alive, not a baby and tamed | yes |
| a happy ghast, a sulfur cube | when it is alive and not a baby | yes | yes |
| each other living entity, also a player | yes | yes | yes |

- **Postconditions:** a document of a cause states whether that cause uses this table. For
  example, `command-item.md`, CMD-ITEM-010, uses it only through the slot for a stack
  (EQP-SLT-002). `dispenser.md`, DSP-BHV-006, uses it for the slot of the component.

Provenance: `black_box_confirmed` (CMD-ITEM-E1: the steps of CMD-ITEM-010). Kind: semantic.
Confidence: high.

### EQP-SLT-002: The slot for a stack

- **Inputs:** a living entity and a stack that is not empty.
- **Behavior:**
  1. When the entity is a sulfur cube, and the stack is in the item tag
     `minecraft:sulfur_cube_swallowable`, the slot for the stack is `body`. Step 2 does not
     apply.
  2. When the stack has the component `equippable`, and the entity can use the slot of the
     component (EQP-SLT-001), the slot for the stack is the slot of the component.
  3. Else the slot for the stack is `mainhand`.
- **Postconditions:** the field `allowed_entities` of the component has no effect on the slot for
  the stack.
- **Edge cases:** for a cow, the slot for stone is `mainhand`, and the slot for
  `iron_chestplate` is `chest`. For a wolf, the slot for `diamond_chestplate` is `chest`. For an
  armor stand, the slot for `saddle` is `mainhand`.

Provenance: `black_box_confirmed` (CMD-ITEM-E1: the steps of CMD-ITEM-010). Kind: semantic.
Confidence: high.

---

## 3. The effects of an equipment write

### EQP-CHG-001: An equipment change

- **Behavior:** an equipment write is an **equipment change** when all these are true:
  1. The old stack and the new stack do not have the same item and components.
  2. The entity is not a spectator.
  3. The entity is not in its first tick. An entity that a command summons, and that the same
     command then changes, is in its first tick.
- An equipment change has the effects of EQP-CHG-002 and EQP-CHG-003, in this order. An
  equipment write that is not an equipment change has no effect of this section.
- **Postconditions:**
  - A write of a stack with only a new count is not an equipment change.
  - The updates to the players who track the entity follow `player-death.md`, PLD-EQP-004. They
    do not depend on the checks of this rule, on the sound or on the game event. Thus a write
    of a new count can give an update. A write that PLD-EQP-004 does not see as a net change,
    for example a write that a later write of the same tick undoes, gives no update.
- **Edge cases:** see EQP-CHG-002 and EQP-CHG-003.

Provenance: `black_box_confirmed` for the sound (CMD-ITEM-E1: `sound-player-same`,
`sound-spectator-chest`, `sound-first-tick`). No step observes the game event of a spectator or
of an entity in its first tick, so that part is `source_suggested`. Kind: semantic. Confidence:
high.

### EQP-CHG-002: The equip sound

- **Behavior:** an equipment change plays a sound when all these are true:
  1. The entity is not silent.
  2. The new stack has the component `equippable`, and the component has an `equip_sound`.
  3. The slot of the component is the slot of the write.
- The sound is the `equip_sound` of the component, with one exception. When the slot is `saddle`,
  and the `equip_sound` is `entity.horse.saddle`, the entity can have its own saddle sound:

  | Entity | Sound |
  |--------|-------|
  | a pig | `entity.pig.saddle` |
  | a strider | `entity.strider.saddle` |
  | a camel | `entity.camel.saddle` |
  | a camel husk | `entity.camel_husk.saddle` |
  | a nautilus, a zombie nautilus, with its eyes in water | `item.nautilus_saddle_underwater_equip` |
  | a nautilus, a zombie nautilus, with its eyes not in water | `item.nautilus_saddle_equip` |
  | each other entity, for example a horse, a llama or a cow | no own sound: the `equip_sound` stays |

- The server plays the sound at the position of the entity, in the sound category of the entity,
  with the volume 1 and the pitch 1. Each player in range receives it, also the entity when it is
  a player.
- **Postconditions:**
  - A component `equippable` with no `equip_sound` gives no sound (`item-stack.md`,
    STK-SHP-028).
  - The exception compares the sound event, not the item. A saddle with the `equip_sound`
    `entity.horse.saddle` on a pig plays `entity.pig.saddle`. A saddle with another
    `equip_sound` on a pig plays that sound.
  - A silent entity still emits the game event of EQP-CHG-003.
- **Edge cases:**
  - `diamond_helmet` into the head of an armor stand gives `item.armor.equip_diamond` in the
    category `neutral` (6). `iron_chestplate` into the chest of a player gives
    `item.armor.equip_iron` in the category `player` (7).
  - Stone into the head, and `iron_chestplate` into the main hand, give no sound: stone has no
    component, and the slot of the chestplate is `chest`.
  - A `saddle` into the `saddle` of a horse, a donkey, a llama, a cow or a happy ghast gives
    `entity.horse.saddle`.
  - A `saddle` into the `saddle` of a zombie nautilus on dry land gives
    `item.nautilus_saddle_equip`.
  - `white_harness` into the `body` of a happy ghast gives `entity.happy_ghast.equip`, the
    `equip_sound` of the harness.
  - On a pig, a `saddle` with the `equip_sound` `block.note_block.bell` gives
    `block.note_block.bell`. A `saddle` with the `equip_sound` `entity.horse.saddle`, written in
    the stack, gives `entity.pig.saddle`. A `saddle` with no `equip_sound` gives no sound.
  - `command-item.md`, CMD-ITEM-023, has a case of the main hand of a player.

Provenance: `black_box_confirmed` (CMD-ITEM-E1: the steps of CMD-ITEM-023; EQP-E1: `saddle-*`,
`harness-happy-ghast`). Kind: semantic. Confidence: high. The seed of the sound packet is
unspecified.

### EQP-CHG-003: The game events `equip` and `unequip`

- **Behavior:** an equipment change emits one game event from the position of the entity, with
  the entity as the source:
  - `equip` when the new stack has the component `equippable`, for any slot of the component;
  - `unequip` in each other case, also when the new stack is not empty.
- A player emits the game event only for a change of an armor slot. Each other living entity
  emits it for each equipment slot.
- **Postconditions:** a sculk sensor in range takes the game event as a vibration. The vibration
  frequency of `equip` is 5, and that of `unequip` is 4.
- **Edge cases:**
  - `diamond_helmet` into the head of an armor stand emits `equip`. Air into the same head emits
    `unequip`.
  - Stone into the main hand of an armor stand emits `unequip`. A `carved_pumpkin` into the main
    hand of an armor stand emits `equip`, but plays no sound (EQP-CHG-002, step 3).
  - A silent armor stand emits `equip` for `diamond_helmet` into its head.
  - A player emits nothing for a change of its main hand, its off hand or its `body`. It emits
    `equip` for `diamond_helmet` into its head, and `unequip` for air into its head.

Provenance: `source_suggested_black_box_confirmed` (EQP-E1: `event-*`). The experiment reads the
vibration frequency of a sculk sensor. Each of the frequencies 4 and 5 also belongs to other game
events, so the event name comes from the reference. Kind: semantic. Confidence: high.

---

## 4. Experiments

Each experiment runs on the vanilla dedicated server of the game version of this document, in
offline mode.

| Id | Steps | Observed result | Rules |
|----|-------|-----------------|-------|
| EQP-E1 | Run the probe scenario `tools/mcrs_minecraft_probe/scenarios/item_effects.json`. It joins two operators, puts mobs with no AI on a stone floor, and puts a tamed nautilus into a closed pool of water. Each step `saddle-*` runs three console lines in one batch: it makes one mob not silent, writes a saddle into its `saddle` slot, and makes the mob silent again. The batch runs in one tick, so no random ambient sound of the mob enters the step. Each step `event-*` places a new sculk sensor near the entity, writes one stack, waits, and reads the `last_vibration_frequency` of the sensor. The sensor is 2 blocks from each armor stand, at `-10 100 1` and `10 100 1`, and 3 blocks from the player, at `0 100 -3`. | The trace `tools/mcrs_minecraft_probe/traces/item_effects.json` has the sounds of each write and the frequency of each sensor. | EQP-CHG-002, EQP-CHG-003, `player-death.md` PLD-EQP-004 |

---

## Intentional deviations

None.

## Unresolved

None.
