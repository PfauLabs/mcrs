# Dispenser: behavioural specification

Version: see `assets/minecraft/version.json`.

This document states the dispenser and the dropper. It states the trigger, the choice of a slot,
the walk over a list of behaviours, each type of behaviour, and the data that selects the list for an
item: the data pack registry `dispense_behavior`, the static registry `dispense_behavior_type` and the
item component `dispense_behavior`.

`block-simulation.md` states the footprint of the dispenser tick. `container-loot.md` states the
loot table of a container. `item-stack.md` states the stack and its components. `projectiles.md`
states the flight of an arrow and of a snowball. `item-entity.md` states the item entity.
`explosions.md` states the priming of TNT. `registry.md` states the synchronisation of the
registries. This document refers to the rules of these documents by id.

## 0. Conventions

### 0.1 Terms

- **Server**, **client**, **viewer**, **tick**: as `login.md` and `entity-tracking.md`, section 0.1,
  define them.
- **Stack**, **empty stack**, **count**: as `item-stack.md`, section 0.1, defines them.
- **Dispenser**: a block `minecraft:dispenser` with its block entity. **Dropper**: a block
  `minecraft:dropper` with its block entity. Both have 9 slots, and both are **launchers**.
- **Facing**: the value of the block state property `facing` of the launcher.
- **Launcher cell**: the cell of the launcher. **Front cell**: the cell next to the launcher cell in
  the direction of the facing.
- **Centre**: the centre of the launcher cell.
- **Direction value**: the number of a direction: down 0, up 1, north 2, south 3, west 4, east 5.
- **Dispensed stack**: the stack in the chosen slot.
- **Behaviour**: one object of a list of the registry `dispense_behavior`. It has a type.
- **List**: the list of the behaviours that a launcher uses for one dispensed stack.
- **Walk**: the run of the behaviours of a list in order (DSP-WLK-002).
- **Success**, **failure**, **stopping failure**: the three results of a behaviour (DSP-WLK-002).
- **Consume with remainder**: the step of DSP-WLK-005.
- **Dispense position** of a scale `s` and an offset `o`: the point `centre + s × F + o`, where `F` is
  the unit vector of the facing.
- **Triangle value** `triangle(m, w)`: the number `m + w × (u1 − u2)`. `u1` and `u2` are independent
  uniform values in the range from 0 to less than 1.
- **Level event**: the clientbound packet `level_event`.
- **Cell box**: the box of one cell. An entity is "in a cell" when its box overlaps the cell box.

### 0.2 Provenance

- `black_box_confirmed`: shown by a game-produced artefact that is cited by path.
- `source_suggested_black_box_confirmed`: taken from the reference implementation, and consistent
  with an artefact that is cited by path.
- `source_suggested`: taken from the reference implementation, with no artefact of this version.
  The confidence is at most medium. Section 8 lists an experiment for each such rule.
- `design`: a choice of this project or of the owner. The rule states the reason.
- `unresolved`: not decided. Section 9 collects these items.

Each rule states its kind, as `docs/spec/README.md` defines it.

### 0.3 Artefacts cited

- `assets/mcrs/reports/registries.json`: the registry report. It gives the 24 ids of the registry
  `minecraft:dispense_behavior_type` (DSP-DAT-002), and the entity types and the blocks that this
  document names.
- `assets/mcrs/reports/packets.json`: the packet id report. Play, clientbound: `game_event` 40,
  `level_event` 48, `level_particles` 49, `sound` 120.
- `assets/mcrs/item_definition/*.json`: the item definitions. The key `minecraft:dispense_behavior`
  of each file gives the entry of the item (DSP-ITM-001).
- The data pack of the game: the block tags `minecraft:convertible_to_mud`, `minecraft:rails`
  and `minecraft:beehives`, the fluid tag `minecraft:water`, and the item tag
  `minecraft:sulfur_cube_swallowable`.

### 0.4 ID prefixes

| Prefix | Subject |
|--------|---------|
| `DSP-DAT` | the registries and the item component |
| `DSP-ITM` | the entry of each vanilla item |
| `DSP-TRG` | the trigger |
| `DSP-SEL` | the choice of a slot |
| `DSP-WLK` | the walk and its events |
| `DSP-BHV` | the types of behaviour. The number is the wire id of the type plus 1 |
| `DSP-DRP` | the dropper |
| `DSP-OMN` | the ominous item spawner |

## 1. The data

**DSP-DAT-001** (`source_suggested`, layout, confidence: high). The registry `minecraft:dispense_behavior`
is a data pack registry and a synchronised registry. Its place in the order of the synchronised
registries is the last one, after `block_sound_set`. The file of an entry is
`data/<namespace>/dispense_behavior/<name>.json`. The value of an entry is a list of behaviours.
It is a JSON array of objects. The configuration packet sends it in the same form as an NBT list
of compounds. An empty list is valid.

**DSP-DAT-002** (`black_box_confirmed`, layout, confidence: high). The registry
`minecraft:dispense_behavior_type` is a static registry. Its ids and wire ids are:

| Wire id | Id | Wire id | Id |
|---------|----|---------|----|
| 0 | `brush_armadillo` | 12 | `insert_into_container` |
| 1 | `charge_respawn_anchor` | 13 | `place_armor_stand` |
| 2 | `convert_to_mud` | 14 | `place_boat` |
| 3 | `drop_item` | 15 | `place_minecart` |
| 4 | `empty_bucket` | 16 | `place_block` |
| 5 | `equip` | 17 | `shear` |
| 6 | `equip_chest` | 18 | `shoot_projectile` |
| 7 | `equip_sulfur_cube` | 19 | `spawn_golem_from_carved_pumpkin` |
| 8 | `fill_bottle` | 20 | `spawn_mob` |
| 9 | `fill_bucket` | 21 | `spawn_tnt` |
| 10 | `grow_plant` | 22 | `spawn_wither_from_wither_skeleton_skull` |
| 11 | `ignite` | 23 | `transform_block` |

Each id is in the namespace `minecraft`. A data pack cannot add a type.

**DSP-DAT-003** (`source_suggested`, layout, confidence: high). This rule and DSP-DAT-004 own the layout
of a behaviour. REG-FLD-334 and REG-FLD-335 of `registry-fields.md` cite them. A behaviour is an
object with the key `type`. The value of `type` is an id of DSP-DAT-002. The other keys depend on the type. An unknown
type, a missing required key or a value that is out of range makes the entry invalid. The loader
reports the error as for each other registry (`registry.md`). A key that the type does not use has
no effect.

| Type | Keys |
|------|------|
| `shoot_projectile` | `offset` (required), `scale` (required), `uncertainty` (required), `power` (required), `sound` (optional). DSP-DAT-004 |
| `transform_block` | `transformer` (required). The id of an entry of the registry `block_transformer`. An inline block transformer is an error |
| each other type | none |

**DSP-DAT-004** (`source_suggested`, layout, confidence: high). The keys of `shoot_projectile` have these
forms:

| Key | Form |
|-----|------|
| `offset` | a list of 3 doubles: `x`, `y` and `z` |
| `scale` | a double |
| `uncertainty` | a float from 0 to 128, with the bounds included |
| `power` | a float from 0 to 128, with the bounds included |
| `sound` | an object with the keys `sound`, `volume` and `pitch`, all required |

The key `sound.sound` is a sound event: an id or an inline sound event. The keys `sound.volume` and
`sound.pitch` are float providers: a number, or an object of the type `constant`, `uniform`,
`clamped_normal` or `trapezoid` (`registry-fields.md`).

**DSP-DAT-005** (`source_suggested`, layout, confidence: high). The item component
`minecraft:dispense_behavior` holds one list. Its value is the id of an entry of the registry
`dispense_behavior`, or an inline list. A save, a command and the clientbound stack form write it.
The stack form carries it as one network NBT (STK-SHP-073 of `item-stack.md`). The client never
reads it.
The default value of each item is the entry `minecraft:default`, except for the items of DSP-ITM-001.
An item stack with no component has the empty list, for example after the removal `!` of the
component in a command. An id that names no entry is invalid.

## 2. The entries and the items

**DSP-DAT-006** (`source_suggested`, layout, confidence: high). The data pack of the game has these entries
of the registry `dispense_behavior`. Each list is in the order of the walk.

| Entry | List |
|-------|------|
| `default` | `equip_sulfur_cube`, `drop_item` |
| `dropper` | `insert_into_container`, `drop_item` |
| `equipment` | `equip`, `drop_item` |
| `armor_stand` | `place_armor_stand` |
| `boat` | `place_boat`, `drop_item` |
| `minecart` | `place_minecart`, `drop_item` |
| `bone_meal` | `grow_plant` |
| `brush` | `brush_armadillo` |
| `carved_pumpkin` | `spawn_golem_from_carved_pumpkin`, `equip_sulfur_cube`, `equip` |
| `wither_skeleton_skull` | `spawn_wither_from_wither_skeleton_skull`, `equip` |
| `chest` | `equip_chest`, `drop_item` |
| `empty_bucket` | `fill_bucket`, `drop_item` |
| `filled_bucket` | `empty_bucket`, `drop_item` |
| `glass_bottle` | `fill_bottle`, `drop_item` |
| `potion` | `convert_to_mud`, `drop_item` |
| `flint_and_steel` | `ignite` |
| `glowstone` | `charge_respawn_anchor`, `equip_sulfur_cube`, `drop_item` |
| `honeycomb` | `transform_block` with `transformer` `minecraft:honeycomb`, `drop_item` |
| `shears` | `shear` |
| `shulker_box` | `place_block` |
| `spawn_egg` | `spawn_mob` |
| `tnt` | `equip_sulfur_cube`, `spawn_tnt` |
| `default_projectile` | `shoot_projectile` with `offset` `[0, 0.1, 0]`, `scale` 0.7 (the f32 0.7 widened to f64), `uncertainty` 6.0, `power` 1.1, no `sound` |
| `thrown_potion` | `shoot_projectile` with `offset` `[0, 0.1, 0]`, `scale` 0.7 (as above), `uncertainty` 3.0, `power` 1.375, no `sound` |
| `fire_charge` | `shoot_projectile` with `offset` `[0, 0, 0]`, `scale` 1.0, `uncertainty` 6.6666665, `power` 1.0, `sound` `minecraft:entity.blaze.shoot` with volume 2.0 and pitch `trapezoid` with `min` 0.8, `max` 1.2, `plateau` 0.0 |
| `wind_charge` | `shoot_projectile` with `offset` `[0, 0, 0]`, `scale` 1.0, `uncertainty` 6.6666665, `power` 1.0, `sound` `minecraft:entity.wind_charge.throw` with volume 0.5 and pitch `uniform` from 0.33333334 up to 0.5 |
| `firework_rocket` | `shoot_projectile` with `offset` `[0, 0, 0]`, `scale` 0.5000099999997474, `uncertainty` 1.0, `power` 0.5, `sound` `minecraft:entity.firework_rocket.shoot` with volume 1.0 and pitch 1.2 |

The entry `dropper` is the list of the dropper (DSP-DRP-001).

**DSP-ITM-001** (`black_box_confirmed`, layout, confidence: high). The item definitions give these entries. An item that the table
does not name has the entry `default`.

| Entry | Items |
|-------|-------|
| `equipment` | the 16 carpets, the 16 harnesses, `saddle`, `shield`, `elytra`, `turtle_helmet`, `wolf_armor`, the helmet, the chestplate and the leggings and the boots of `leather`, `chainmail`, `copper`, `iron`, `golden`, `diamond` and `netherite`, the horse armor of `leather`, `copper`, `iron`, `golden` and `diamond`, the nautilus armor of `copper`, `iron`, `golden`, `diamond` and `netherite`, and the heads `creeper_head`, `dragon_head`, `piglin_head`, `player_head`, `skeleton_skull` and `zombie_head` |
| `default_projectile` | `arrow`, `spectral_arrow`, `tipped_arrow`, `egg`, `blue_egg`, `brown_egg`, `snowball`, `ice_ball` |
| `thrown_potion` | `splash_potion`, `lingering_potion`, `experience_bottle` |
| `fire_charge`, `wind_charge`, `firework_rocket` | the item of the same name |
| `filled_bucket` | `water_bucket`, `lava_bucket`, `powder_snow_bucket`, `cod_bucket`, `salmon_bucket`, `pufferfish_bucket`, `tropical_fish_bucket`, `axolotl_bucket`, `tadpole_bucket`, `sulfur_cube_bucket` |
| `empty_bucket` | `bucket` |
| `boat` | the 22 boats, chest boats and rafts |
| `minecart` | `minecart`, `chest_minecart`, `furnace_minecart`, `hopper_minecart`, `tnt_minecart`, `command_block_minecart` |
| `spawn_egg` | the 89 spawn eggs |
| `shulker_box` | the 17 shulker boxes |
| `armor_stand`, `bone_meal`, `brush`, `carved_pumpkin`, `chest`, `flint_and_steel`, `glass_bottle`, `glowstone`, `honeycomb`, `potion`, `shears`, `tnt`, `wither_skeleton_skull` | the item of the same name |

The item `trident` has the entry `default`. The item `ender_pearl` has the entry `default`.

## 3. The trigger and the choice of a slot

**DSP-TRG-001** (`source_suggested`, semantic, confidence: high). A launcher reacts to a neighbour update. The
launcher "has power" when the launcher cell, or the cell above it, receives a redstone signal greater
than 0 from at least one of its 6 neighbours. Thus a launcher reacts to the signal of the cell above
it, as a piston does. The state property `triggered` of the launcher is a flag of this reaction.

1. When the launcher has power and `triggered` is false, the server schedules a block tick of the
   launcher cell with the delay of 4 ticks, and sets `triggered` to true. The set sends the block to
   the viewers and makes no neighbour update.
2. When the launcher has no power and `triggered` is true, the server sets `triggered` to false.
   The set has the same flags as in step 1. The server cancels no scheduled tick.
3. Else the server does nothing.

**DSP-TRG-002** (`source_suggested`, semantic, confidence: high). The scheduled tick of the launcher
dispenses one stack (DSP-SEL-001). The tick does not read `triggered` and does not read the power.
Thus a pulse that ends before the tick still dispenses once. A launcher cell with no block entity of
the launcher type does nothing.

**DSP-SEL-001** (`source_suggested`, semantic, confidence: high). The dispense step does these actions in order:

1. When the block entity has a loot table, the server rolls it (`container-loot.md`).
2. The server chooses a slot with a stack that is not empty. Each such slot has the same probability.
3. When no slot is chosen, the server sends a level event of the type 1001 with the data 0 at
   the launcher cell, and the game event `block_activate` at the launcher cell, with the launcher block state
   as the cause. The step ends.
4. Else the server selects the list (DSP-SEL-002) and runs the walk (DSP-WLK-002) on the stack of the slot.
   The result of the walk is the new stack of the slot.

**DSP-SEL-002** (`source_suggested`, semantic, confidence: high). The list of a dispensed stack is:

- for a dropper, the entry `dropper` (DSP-DRP-001);
- for a dispenser, when the item belongs to a feature that the world does not enable, the list
  with the one behaviour `drop_item`;
- for a dispenser, else the value of the component `dispense_behavior` of the stack, or the empty
  list when the stack has no such component.

## 4. The walk

**DSP-WLK-001** (`source_suggested`, semantic, confidence: high). Each behaviour has one of these results
for the dispensed stack: success with a resulting stack, failure, or stopping failure. A behaviour of
this document can change the dispensed stack in place, for example reduce its count. The resulting
stack of a success replaces the stack of the chosen slot. A stack with the count 0 is an empty slot.

**DSP-WLK-002** (`source_suggested`, semantic, confidence: high). The walk runs the behaviours of the list in order.
For each behaviour it does these steps:

1. Run the behaviour.
2. After a failure, continue with the next behaviour.
3. After a success, send the animation of the behaviour, then play the success sound of the
   behaviour, and end the walk. The stack of the slot becomes the stack of the success.
4. After a stopping failure, send the animation of the behaviour, then play the failure sound of the
   behaviour, and end the walk. The stack of the slot stays as the behaviour left it.

When the list ends and no behaviour has stopped the walk, including an empty list, the server plays
the default failure sound and sends the default animation. The stack of the slot stays as the
behaviours left it.

**DSP-WLK-003** (`source_suggested`, wire, confidence: high). The default sounds and the default animation
are level events at the launcher cell:

| Event | Type | Data |
|-------|------|------|
| default success sound | 1000 | 0 |
| default failure sound | 1001 | 0 |
| default animation | 2000 | the direction value of the facing |

A sound that a behaviour plays in place of a default sound, and the cases with no event, are in the
rule of that behaviour. A level event reaches each player of the dimension within 64 blocks of the
launcher cell, as in BRK-BRK-006.

**DSP-WLK-004** (`source_suggested`, semantic, confidence: high). A behaviour that has no rule of its own for
the sound or the animation uses the defaults of DSP-WLK-003. These behaviours change them:

| Type | Success sound | Failure sound | Animation |
|------|---------------|---------------|-----------|
| `shoot_projectile` | its own sound (DSP-BHV-019) | default | default |
| `ignite` | the sound of DSP-BHV-012 | default | default |
| `fill_bottle` | the sound of DSP-BHV-009 | default | default |
| `insert_into_container` | none | none | none |

**DSP-WLK-005** (`source_suggested`, semantic, confidence: high). To consume with remainder an item `R` means:

1. Reduce the count of the dispensed stack by 1.
2. When the count is now 0, the result is a success with the stack `R` (count 1).
3. Else the server tries to put `R` into the launcher: it goes through the slots in order, and adds
   the item to each slot that is empty or that holds a stack with the same item and the same components,
   up to the maximum stack size of the item, until `R` is empty.
4. When part of `R` does not fit, the server makes an item entity of that part as `drop_item` does
   (DSP-BHV-004), sends the level event 1000, and then the level event 2000 with the direction value
   of the facing.
5. The result is a success with the dispensed stack.

## 5. The types of behaviour

Each rule gives the conditions of success and of failure. "The stack decreases" means the count of the
dispensed stack decreases by 1 at the success. A rule that names an entity "in the front cell" means
the entities that are in the front cell. The game does not order these entities, so a rule that takes
"the first" entity leaves the choice among two or more candidates unspecified.

**DSP-BHV-001** (`source_suggested`, semantic, confidence: medium). `brush_armadillo`. The behaviour looks for a living
armadillo in the front cell that is an adult. For the first one, it makes the drop of the loot table
`gameplay/armadillo_brush` at the armadillo, plays the sound `entity.armadillo.brush` of the armadillo
and sends the game event `entity_interact` from it. Then the item loses 16 durability, and the result is
a success. When the item cannot take 16, it breaks. A baby armadillo, a dead armadillo and no armadillo give a failure.

**DSP-BHV-002** (`source_suggested`, semantic, confidence: high). `charge_respawn_anchor`.

- The front block is not a `respawn_anchor`: failure.
- The charge of the anchor is 4: stopping failure. No other behaviour of the list runs.
- Else the anchor charges by 1 as a charge by a player with `glowstone` does, the stack decreases and the result is a success.

**DSP-BHV-003** (`source_suggested`, semantic, confidence: high). `convert_to_mud`. The behaviour needs a stack with
the potion contents of the potion `water`, and a front block in the block tag `convertible_to_mud`. Else it is a failure.
On success it does these actions in order:

1. It sends 5 `level_particles` packets with the particle `splash`: 1 particle each, the offsets 0, the speed 1.0. The
   position of each is `(x + u1, y + 1, z + u2)`, where `(x, y, z)` is the launcher cell and `u1` and `u2` are new
   uniform values for each packet.
2. It plays the sound `item.bottle.empty` at the launcher cell, category `blocks`, volume 1.0 and pitch 1.0.
3. It sends the game event `fluid_place` at the launcher cell.
4. It sets the front cell to `mud`, with a block update.
5. It consumes with remainder a `glass_bottle`.

**DSP-BHV-004** (`source_suggested`, semantic, confidence: high). `drop_item`. The behaviour splits 1 item from the dispensed
stack and makes an item entity of it. The result is always a success. The item entity has these values:

- the position of the dispense position with the scale 0.7 and the offset 0, with the `y` reduced by 0.125 when
  the facing is up or down, and by 0.15625 otherwise;
- the pickup delay 0 and no thrower;
- the velocity, with `p = 0.2 + 0.1 × u` for a new uniform value `u`: `x = triangle(Fx × p, 0.1033650)`,
  `y = triangle(0.2, 0.1033650)` and `z = triangle(Fz × p, 0.1033650)`. `Fx` and `Fz` are the horizontal step of the facing.
  Each triangle value uses two new uniform values. The width 0.1033650 is 0.0172275 × 6.

The server also sends the spawn bundle of the item entity (`item-entity.md`, IEN-NET-001).

**DSP-BHV-005** (`source_suggested`, semantic, confidence: medium). `empty_bucket`. The dispensed item must be a bucket that
holds a fluid, a solid or a mob. Else it is a failure. The behaviour acts on the front cell as a use of the bucket by
a player who does not sneak, with no clicked block: it never moves to a second cell. On success it consumes with
remainder an empty `bucket`.

- A bucket of a fluid fails when the front block is not air, cannot be replaced by the fluid and is not a liquid container
  that takes the fluid. Else, for `water` where the environment attribute `gameplay/water_evaporates` is true at the
  front cell, no block changes. The sound `block.fire.extinguish` plays at the front cell, category `blocks`, volume 0.5
  and pitch `2.6 + 0.8 × (u1 − u2)`. The server sends one `level_particles` packet with the particle `large_smoke`,
  count 8, the offsets 1.0, 1.0 and 1.0, speed 0.0, at the corner of the front cell. The result is a success.
- Else, for `water` in a liquid container block, the container takes the water as a waterlogged state, and the placing sound below plays.
- Else, a block that can be replaced and is not a liquid breaks with its drops, and the front cell becomes the source
  block of the fluid. When the set fails and the old state was not a source of a fluid, the result is a failure.
- The sound of a success that places a fluid is `item.bucket.empty_lava` for `lava`, and `item.bucket.empty` for the other fluids, both at
  the front cell, category `blocks`, volume 1.0 and pitch 1.0. The server also sends the game event `fluid_place`.
- A bucket of powder snow needs air in the front cell, and sets it to `powder_snow`. It plays `item.bucket.empty_powder_snow` and sends the game event `fluid_place`.
- A bucket of a mob places its fluid as above, when the fluid is not empty. Then it makes the mob in the front cell
  (the mob of a bucket in `mob-animals.md`), sets the mob as "from a bucket", loads the entity data of the bucket,
  and plays the ambient sound of the mob. It also sends the game event `entity_place` from the launcher cell.

**DSP-BHV-006** (`source_suggested`, semantic, confidence: high). `equip`. The behaviour takes the entities in the front cell
for which all these are true:

- the entity is a living entity, is alive and is not a spectator;
- the stack has the component `equippable` with `dispensable` true;
- the slot of `equippable` is a slot that the entity can use (`equipment.md`, EQP-SLT-001), and the entity type is in the `allowed_entities` of
  the component, when it has them;
- that slot of the entity is empty;
- the entity accepts the slot from a dispenser. A mob accepts it when it can pick up loot. A pig and a
  strider also accept the `saddle` slot. A happy ghast and a sulfur cube accept only the `body` slot. A horse type
  accepts the `body` and the `saddle` slots when it is tamed. A fox, a dolphin and a panda accept only the main
  hand and only when they can pick up loot. An allay accepts no slot. Each other living entity,
  also a player, accepts each slot.

When no entity qualifies, the behaviour is a failure. Else it moves 1 item of the stack into that slot of the first
entity. This move is an equipment write (`equipment.md`). When it is an equipment change (EQP-CHG-001), it has the
equip sound of EQP-CHG-002 and the game events `equip` and `unequip` of EQP-CHG-003. When the entity is a mob, the item always drops when the mob dies, and the mob does not despawn
(it needs persistence). The result is a success.

**DSP-BHV-007** (`source_suggested`, semantic, confidence: high). `equip_chest`. The behaviour looks in the front cell for a
living, tamed donkey, mule, llama or trader llama with no chest. It gives the chest to the first such entity whose chest slot
takes the stack. It plays the chest equip sound of that entity at the front cell, category `blocks`, volume 1.0, and
pitch `1.0 + 0.2 × (u1 − u2)`. The stack decreases, and the result is a success. Else it is a failure.

**DSP-BHV-008** (`source_suggested`, semantic, confidence: medium). `equip_sulfur_cube`. The dispensed item must be in the item
tag `sulfur_cube_swallowable`. Else the behaviour is a failure. It also fails when no sulfur cube in the front cell accepts the
item. A sulfur cube accepts an item when it is not a baby, is not primed and does not already hold the same item
as the dispensed item. When it holds another item, the held item drops. The cube then holds 1 item of the stack. The stack
decreases, and the result is a success.

**DSP-BHV-009** (`source_suggested`, semantic, confidence: high). `fill_bottle`. The front cell decides:

- A block in the tag `beehives` that is a bee nest or a beehive with `honey_level` of 5 or more: the bees come out and the honey
  level resets as when a player takes honey (the rules of the block). The result item is `honey_bottle`.
- Else, a front cell that holds `water` as a fluid: the result item is a `potion` with the potion `water`.
- Else it is a failure.

On success the server sends the game event `fluid_pickup` at the launcher cell, and consumes with remainder the result item.
The success sound is not the default one. It is `item.bottle.fill` at the point of the centre that moves 0.5 along the facing,
category `blocks`, volume 1.0 and pitch 1.0.

**DSP-BHV-010** (`source_suggested`, semantic, confidence: medium). `fill_bucket`. The front block must be a block that a bucket
can pick up (a source block of `water` or `lava`, `powder_snow`, or a block that holds water, such as a waterlogged block or
a kelp). Else, or when the pick-up gives no item, it is a failure. On success the block loses the fluid or becomes air as for a player,
the pick-up sound of the block plays at the front cell (category `blocks`, volume 1.0, pitch 1.0), and the server sends the game
event `fluid_pickup` at the front cell. The behaviour consumes with remainder the filled bucket item that the pick-up gives.

**DSP-BHV-011** (`source_suggested`, semantic, confidence: medium). `grow_plant`. The behaviour acts as a use of `bone_meal` by a player
on the front cell, with no player. It first tries the growth of a crop or of a plant that grows with the random tick (a crop,
a sapling, a grass block spread, and so on), and then the growth of a water plant. When one of them acts, it uses 1 item of the stack,
sends the level event 1505 with the data 15 at the front cell, and the result is a success. Else it is a failure.

**DSP-BHV-012** (`source_suggested`, semantic, confidence: medium). `ignite`. The behaviour tries these actions in order and uses the
first that works:

1. A sulfur cube in the front cell that can explode: it primes the cube with the normal fuse.
2. When the front cell holds air and the fire block of the cell below survives there, or the cell is in the frame of a nether portal
   with a free portal shape: it sets the cell to `fire` or `soul_fire`, as a use of `flint_and_steel` on a block does, and sends
   the game event `block_place`.
3. When the front block is an unlit campfire, an unlit candle or an unlit candle cake: it sets `lit` to true, and
   sends the game event `block_change`.
4. When the front block is `tnt`: it primes the TNT with no owner and removes the block
   without a drop (`explosions.md`).

When none works, the result is a failure. Else the item loses 1 durability, and the result is a success. When the item
breaks, the slot is empty. The success sound is `item.flintandsteel.use` at the front cell, category `blocks`, volume 1.0 and
pitch `0.8 + 0.4 × u`, not the default one.

**DSP-BHV-013** (`source_suggested`, semantic, confidence: high). `insert_into_container`. The behaviour acts only on a stack that a dropper
holds (DSP-DRP-001). It looks for a container at the front cell: a block with a container, or a container entity such
as a minecart with a chest. With no container it is a failure. Else it moves 1 item into the container, from the face that looks
toward the dropper, with the rules of a hopper that moves an item. When all of that 1 item goes in, the result is a success with the
stack that has 1 item less. Else it is a stopping failure. It plays no sound and sends no animation in each case.

**DSP-BHV-014** (`source_suggested`, semantic, confidence: medium). `place_armor_stand`. The behaviour makes an `armor_stand` at the
bottom centre of the front cell. It applies the components of the stack and the entity data of the stack as when a player places it.
The yaw of the armor stand is the yaw of the facing (the yaw 0 for south, 90 for west, 180 for north, 270 for east, and 0 when the facing is
vertical). It plays the sound `entity.armor_stand.place` at the armor stand, category `blocks`, volume 0.75 and pitch 0.8. The stack decreases.
The behaviour makes no collision check, and the result is a success.

**DSP-BHV-015** (`source_suggested`, semantic, confidence: medium). `place_boat`. The entity type comes from the component `entity_data` of the
stack. A stack with no type gives a failure. Let `h` be the width of the type. The behaviour looks at the front cell:

- When it holds `water` as a fluid, the boat starts 1.0 higher than the base position below.
- Else when it holds air and the cell below it holds `water` as a fluid, the boat starts with no raise.
- Else it is a failure.

The base position is `(cx + Fx × (0.5625 + h / 2), cy + Fy × 1.125, cz + Fz × (0.5625 + h / 2))`, with `(cx, cy, cz)` the centre.
The boat gets the components and the entity data of the stack, the yaw of the facing, and then enters the world. The stack decreases,
and the result is a success. When the created entity is not a boat, the result is a failure.

**DSP-BHV-016** (`source_suggested`, semantic, confidence: medium). `place_minecart`. The entity type comes from the component `entity_data`.
The base position is `(cx + Fx × 1.125, floor(cy) + Fy, cz + Fz × 1.125)`. The front cell decides the offset on `y`:

| Front cell | Offset |
|------------|--------|
| a block in the tag `rails`, the rail is a slope | 0.6 |
| a block in the tag `rails`, the rail is not a slope | 0.1 |
| air, the cell below is a rail in the tag `rails`, the facing is not down and that rail is a slope | −0.4 |
| air, the cell below is a rail in the tag `rails`, other cases | −0.9 |
| each other case | failure |

A rail that is not a rail with a shape property counts as a flat rail. The minecart gets the components and the entity data of the stack,
and enters the world. The stack decreases, and the result is a success. A stack with no type gives a failure.

**DSP-BHV-017** (`source_suggested`, semantic, confidence: medium). `place_block`. The dispensed item must be a block item. Else it is a
failure. The behaviour places the block at the front cell as a block item with no player does. The clicked face is the facing when the cell
below the front cell is air, and up otherwise. The placement may replace only a block that is replaceable. The look directions of the placement are
down first and then the order that depends on the facing. The placement fails when the placement cannot be done there. An error during the
placement gives a failure, and no other behaviour of the list changes that. The result of a placement that acts is a success, and the
stack decreases as for a placement.

**DSP-BHV-018** (`source_suggested`, semantic, confidence: high). `shear`. The behaviour tries these actions in order:

1. A block in the tag `beehives` that is a bee nest or a beehive with `honey_level` of 5 or more: the sound `block.beehive.shear` plays at the
   front cell, the block drops its honeycombs, the bees come out, the honey level resets and the game event `shear` is sent at
   the front cell.
2. A non-spectator entity in the front cell that has a leash: it removes all leash connections of that entity.
3. A living entity in the front cell that can be sheared and is ready for it: it is sheared as by a player, with the sound source `blocks`, and
   the game event `shear` is sent at the front cell.

When none of the actions acts, the result is a failure. Else the item loses 1 durability, and the result is a success.

**DSP-BHV-019** (`source_suggested`, semantic, confidence: medium). `shoot_projectile`. The dispensed item must be an item that makes a projectile:
the items of DSP-ITM-001 with the entries `default_projectile`, `thrown_potion`, `fire_charge`, `wind_charge` and `firework_rocket`, and an item
of a data pack that has the projectile property. Else it is a failure. The projectile starts at the dispense position of the behaviour,
with its `scale` and its `offset`.

The entity of each item is:

| Item | Entity |
|------|--------|
| `arrow`, `tipped_arrow` | `arrow` with a copy of 1 item, and the pickup status "allowed" |
| `spectral_arrow` | `spectral_arrow` with a copy of 1 item, and the pickup status "allowed" |
| `egg`, `blue_egg`, `brown_egg` | `egg` with the stack |
| `snowball` | `snowball` with the stack |
| `ice_ball` | `ice_ball` with the stack |
| `experience_bottle` | `experience_bottle` with the stack |
| `splash_potion` | `splash_potion` with the stack |
| `lingering_potion` | `lingering_potion` with the stack |
| `fire_charge` | `small_fireball` with the stack, and a direction that is the facing plus noise (below) |
| `wind_charge` | `wind_charge` with a velocity that is the facing plus noise (below) |
| `firework_rocket` | `firework_rocket` with a copy of 1 item, flagged as shot at an angle |

For the entities other than the `fire_charge` and the `wind_charge`, the velocity is as in `projectiles.md`, PRJ-LCH-003, steps 2 to 4, with the
unit vector of the facing as the direction, with `uncertainty` as the inaccuracy `i` and with `power` as the speed `s`. The launcher gives no motion
to the projectile, and the projectile has no owner. For the `fire_charge` and the `wind_charge`, each component of the direction is
`triangle(F, 0.11485)`, with `F` the step of the facing on that axis, and the uncertainty and the power of the behaviour do not change
the direction. The `small_fireball` normalises that direction. The `wind_charge` takes the direction as its velocity with no normalisation.
The stack decreases.

The success sound is the `sound` of the behaviour. The default `sound` is `minecraft:block.dispenser.launch` with volume 1.0 and pitch 1.2.
The server samples the volume and the pitch from their providers, and plays the sound at the point of the centre that moves 0.5 along the
facing, category `blocks`. The server sends the default animation (DSP-WLK-003) and does not send the default success sound.

**DSP-BHV-020** (`source_suggested`, semantic, confidence: high). `spawn_golem_from_carved_pumpkin`. The front cell must be air, and a golem
must be buildable with a carved pumpkin at that cell, as when a player places the pumpkin. Else it is a failure. The behaviour sets the front cell to
`carved_pumpkin` with its default state, which builds the golem, sends the game event `block_place`, decreases the stack and returns a success.

**DSP-BHV-021** (`source_suggested`, semantic, confidence: medium). `spawn_mob`. The entity type comes from the component `entity_data` of the
stack. A stack with no type gives a failure. The behaviour makes the entity at the front cell, with the spawn reason "dispenser". The horizontal position is the
cell centre, and the yaw is random. When the facing is up, the `y` is the `y` of the cell. Else the entity moves down: the `y` is the `y` of the cell plus
`1 + d`, where `d` is the distance (0 or less, at most 1 down) that the box of the entity can fall in the cell. The entity gets the components and the entity data of the stack.
A mob gets its natural spawn finalisation and plays its ambient sound. When no entity enters the world, or an error happens, the result is a failure. Else the stack decreases,
the server sends the game event `entity_place` at the launcher cell, and the result is a success.

**DSP-BHV-022** (`source_suggested`, semantic, confidence: high). `spawn_tnt`. When the game rule `tnt_explodes` is false, the behaviour is a failure. Else it makes
a primed TNT with no owner at `(x + 0.5, y, z + 0.5)` of the front cell, plays the sound `entity.tnt.primed` at it, category `blocks`, and sends the game event
`entity_place` at the front cell. The stack decreases, and the result is a success.

**DSP-BHV-023** (`source_suggested`, semantic, confidence: high). `spawn_wither_from_wither_skeleton_skull`. The front cell must be air, and the wither must
be buildable there, as when a player places a head. Else it is a failure. The behaviour sets the front cell to `wither_skeleton_skull` with the rotation segment of the
facing, sends the game event `block_place`, and checks the pattern of the wither. The stack decreases, and the result is a success.

**DSP-BHV-024** (`source_suggested`, semantic, confidence: medium). `transform_block`. The behaviour applies the block transformer to the front block as a use of the item
by a use with no player. The face is the opposite of the facing, and the click point is the point of the centre that moves 0.50001 along the facing. Each transform of the
transformer is tried in order, and the first that gives a state acts, if its face is not forbidden. For the transformer `honeycomb`, an unwaxed copper block becomes
its waxed form, the sound `item.honeycomb.wax_on` plays, the level event 3003 is sent, and the game event `block_change` is sent at the block. The stack decreases by the
amount that the transformer consumes. When a transform acts, the result is a success with the stack that the transform returns or, when it returns none, with the dispensed stack.
Else it is a failure.

## 6. The dropper

**DSP-DRP-001** (`source_suggested`, semantic, confidence: high). A dropper ignores the component `dispense_behavior` of the stack. It always uses the entry `minecraft:dropper`.
Thus a dropper never fires a projectile, never places a block and never equips an entity. It inserts one item into the container in front of it, and
else drops it. The dropper uses DSP-TRG-001 to DSP-WLK-005 as the dispenser does. A dropper whose container in front is full gives a stopping failure. It then sends no event,
and the stack stays.

## 7. The ominous item spawner

**DSP-OMN-001** (`source_suggested`, semantic, confidence: medium). When an ominous item spawner ends and its item makes a projectile (the condition of DSP-BHV-019), the server
takes the first behaviour of the type `shoot_projectile` in the list of the item. When the list has none, the server uses the behaviour with the `scale` 0.7, the `offset`
`[0, 0.1, 0]`, the `uncertainty` 6.0, the `power` 1.1 and no `sound`. When the behaviour has a `sound`, the server plays it at the position of the spawner, with the sound
source of the spawner, and with the volume and the pitch that it samples. The server then makes the projectile at the position of the spawner with the direction down
(the step 0, −1, 0), with that `power` and that `uncertainty`, and sets the spawner as its owner. The `scale` and the `offset` do not apply.

## 8. Experiments

Use a vanilla server of the game version of `assets/minecraft/version.json`, with `online-mode=false`, `level-type=minecraft:flat`
and `network-compression-threshold=-1`. Connect one scripted client at `(0.5, -60, 0.5)`. Put a dispenser or a
dropper with `setblock` and fill its slots with `item replace`. Power it with a lever that the script toggles. Read the packets that arrive after the toggle.

| Experiment | Steps | Rules |
|------------|-------|-------|
| E1 | Power a dispenser for 1 tick and for 4 ticks. Power it again from the cell above. Read the block updates and the times of the events. | DSP-TRG-001, DSP-TRG-002 |
| E2 | Fill 3 slots, power the dispenser 3000 times, count the slot of each dispense. | DSP-SEL-001 |
| E3 | Power an empty dispenser. Read the level events and the game events. | DSP-SEL-001 |
| E4 | Give a stack with `dispense_behavior=[]` and a stack with `dispense_behavior="minecraft:tnt"`. Dispense each. | DSP-SEL-002, DSP-DAT-005 |
| E5 | Load a data pack with a new entry that holds `shoot_projectile` with a sound and `drop_item`. Give an item with this entry. Dispense it. | DSP-DAT-001 to DSP-DAT-004, DSP-WLK-002 |
| E6 | Join a new client. Read the `registry_data` packet and the item stack packets. | DSP-DAT-001, DSP-DAT-005 |
| E7 | Dispense a stone with a sulfur cube in the front cell and with none. Dispense a shulker box over air and over a block. | DSP-DAT-006, DSP-BHV-008, DSP-BHV-017 |
| E8 | Dispense 1000 stone items. Read each item entity position and velocity. | DSP-BHV-004 |
| E9 | Dispense each of: a water bucket, a lava bucket, a powder snow bucket and a fish bucket on air, on a replaceable block, on a waterlogged slab, and in the nether. Dispense an empty bucket on a water source and on flowing water. | DSP-BHV-005, DSP-BHV-010, DSP-WLK-005 |
| E10 | Dispense an empty bottle on water and on a full beehive. Dispense a water bottle on dirt and on stone. Read the particles and the sounds. | DSP-BHV-003, DSP-BHV-009 |
| E11 | Dispense flint and steel on air, on an unlit campfire, on TNT and on a stone. Dispense TNT with the game rule `tnt_explodes` true and false (DSP-BHV-022). | DSP-BHV-012, DSP-BHV-022 |
| E12 | Dispense glowstone on a respawn anchor with the charge 0 and 4. Read the level events. | DSP-BHV-002 |
| E13 | Dispense shears on a sheep, a leashed pig and a full beehive. Dispense a brush on an adult and on a baby armadillo. | DSP-BHV-001, DSP-BHV-018 |
| E14 | Dispense each projectile item. Read the position, the velocity and the sound of the projectile entity. Repeat each 200 times for the two noise forms. | DSP-BHV-019 |
| E15 | Dispense armor on a zombie that can pick up loot, a zombie that cannot, a pig, a tamed horse, an allay and a player. Dispense a saddle on a pig. | DSP-BHV-006 |
| E16 | Dispense a chest on a tamed and an untamed donkey. Dispense an armor stand, a boat on water and over water, a minecart on a rail, a slope rail and over a rail. | DSP-BHV-007, DSP-BHV-014 to DSP-BHV-016 |
| E17 | Dispense a spawn egg facing up and facing north, on a slab. Dispense a carved pumpkin where a golem is possible and not possible. Dispense a wither skull on a built pattern. | DSP-BHV-020, DSP-BHV-021, DSP-BHV-023 |
| E18 | Dispense honeycomb on a copper block and on a waxed block. | DSP-BHV-024 |
| E19 | Power a dropper with a chest in front, then with a full chest, then with no container. Power it with a stack that has a `dispense_behavior` of `minecraft:tnt`. | DSP-DRP-001, DSP-BHV-013 |
| E20 | Spawn an ominous item spawner that holds an arrow, a wind charge and a cooked porkchop. Read the sounds and the projectile velocity. | DSP-OMN-001 |
| E21 | Give a dispensed stack of an item of a disabled feature. | DSP-SEL-002 |

## 9. Unresolved

- **U1**: DSP-BHV-013. The rules of a hopper that moves an item into a container (the sided slots, the full stack, the cooldown of a hopper target) have no specification.
- **U2**: DSP-BHV-005 and DSP-BHV-010. The use of a bucket by a player has no specification. The two rules state the dispenser case only.
- **U3**: DSP-BHV-006, DSP-BHV-008, DSP-BHV-012 and DSP-BHV-021. The state of the entities (a sulfur cube, a mob spawn finalisation, the explosion data of a sulfur cube) belongs to specifications of
  the mobs that do not exist.
- **U4**: DSP-BHV-011 and DSP-BHV-024. The growth of a plant by bone meal and the data of the block transformers have no specification.
- **U5**: DSP-BHV-019. The speed of a `small_fireball` and of a `wind_charge` from a direction vector, and the stack form of an item entity that a data pack declares as a projectile.
