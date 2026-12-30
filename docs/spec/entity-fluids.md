# Entities in fluids: behavioural specification

Version: see `assets/minecraft/version.json`.

This document is the fluid model that `entity-physics.md` refers to. It states when an entity
touches a fluid, when its eyes are in a fluid, and how a current moves it. It states how a player
moves in water and in lava, and how a bubble column moves an entity. The document does not
prescribe an architecture.

## 0. Conventions

### 0.1 Terms

- **Server**, **client**, **tick**, **entity**, **living entity**, **box**, **position**,
  **velocity** (`v`), **eye height**, **f32**, **f64**: as `entity-physics.md`, section 0.1, defines
  them. The **bottom** of a box is its minimum `y`.
- **Fluid**: `minecraft:water` or `minecraft:lava`. A source and a flowing fluid with one id are
  the same fluid.
- **Fluid cell**: a block position whose block state holds a fluid. A waterlogged block and
  `bubble_column` hold water.
- **Amount**: the integer from 1 to 8 of the fluid in a fluid cell. A source has the amount 8.
- **Level height** of a fluid cell: `f32(amount) / 9.0F`.
- **Surface height** of a fluid cell: FLD-SURF-001. The **surface** is at the `y` of the cell plus
  the surface height.
- **Falling fluid**: a fluid that is not a source and has the amount 8. A block above fed it. A fluid
  cell that is not a source and does not fall has an amount from 1 to 7.
- **Fluid box** of an entity: FLD-DET-001.
- **In** a fluid, **in water**, **in lava**, **fluid height**: FLD-DET-002.
- **Fluid test**: the computation of FLD-DET-002 and FLD-EYE-001. FLD-DET-004 states its moment.
- **Path contact**: FLD-DET-003.
- **Eyes in** a fluid, **eyes in water**: FLD-EYE-001.
- **Affected by fluids**: each entity, except a player with the flight state on.
- **Jump threshold**: 0.0 when the eye height is less than 0.4, else 0.4.

### 0.2 Provenance, kind and observer

The labels of `registry.md`, section 0.3, apply. The kinds of rule are those of `README.md`,
section "Semantics, not accidents". The observer of each rule is the vanilla client. It computes
the motion of its own player from these rules. It shows the motion that the server computes for
each other entity. A rule for the own player must agree with the client exactly, or the server
moves the player back.

### 0.3 ID prefixes

| Prefix | Subject |
|--------|---------|
| `FLD-SURF` | the surface of a fluid cell |
| `FLD-DET` | the contact of an entity with a fluid |
| `FLD-EYE` | the eyes in a fluid |
| `FLD-CUR` | the flow of a fluid cell and the current |
| `FLD-PHY` | the motion of a living entity in water and in lava |
| `FLD-BBL` | the bubble column |
| `FLD-DEV` | intentional deviations |

### 0.4 Data of the fluids

| Fluid | Current strength | Fall multiplier |
|-------|------------------|-----------------|
| `minecraft:water` | 0.014 | `0.0F` |
| `minecraft:lava` | 0.0023333333333333335, or 0.007 in a dimension with the attribute `fast_lava` | `0.5F` |

### 0.5 Artefacts cited

- The data pack: the fluid tags `swimmable` and `entity_floatable`, the block tag
  `blocks_fluid_flow` and the entity type tag `can_float_while_ridden`.
- The recordings of the experiments of section 8, in
  `tools/mcrs_minecraft_client_recorder/recordings/fluid/`, game version `26.4`. A vanilla client
  played each step with the input agent of `tools/vanilla-client`. A rule cites a recording by its
  file name without the extension `.txt`.

---

## 1. The surface of a fluid cell

### FLD-SURF-001: Surface height

- **Inputs:** a fluid cell; the cell above it.
- **Behavior:** the surface height is 1 when the cell above holds the same fluid. Else it is the
  level height.
- **Postconditions:** a source with no fluid above has the surface height `8/9`.

Provenance: `source_suggested`. Kind: client agreement. Confidence: medium.

### FLD-SURF-002: Surface height for the eyes

- **Inputs:** a fluid cell; the block above it.
- **Behavior:** the eyes and the camera use another surface height. It is 1 when the fluid is a
  source and the bottom face of the block above is sturdy. Else it is the surface height. A face is
  sturdy when the face of the support shape passes the full test (`block-support.md`, SUP-FACE-001
  and SUP-FACE-002).
- **Postconditions:** under a ceiling of full blocks, a source has the surface height 1 for the
  eyes and `8/9` for the box of an entity.

Provenance: `source_suggested`. Kind: client agreement. Confidence: medium.

---

## 2. The contact with a fluid

### FLD-DET-001: Fluid box

- **Inputs:** the box of the entity; its vehicle.
- **Behavior:**
  1. The fluid box is the box of the entity at the moment of the fluid test (FLD-DET-004), made
     smaller by 0.001 on each side. The box is the one of `entity-physics.md`, section 2. The yaw of
     the entity does not turn it.
  2. A boat or a raft that is not under water cuts the fluid box of its passenger. The part below
     the top of the box of the vehicle does not count. When no part is left, the passenger has no
     fluid box.
  3. Each other vehicle changes nothing.
- **Postconditions:** a boat or a raft is under water when the surface of its water is more than
  0.001 above the top of its box. The cell must be at that top. A player in a boat that floats
  touches no water, although the box of the player extends below the surface.
- **Edge cases:**
  - The box of a `slime`, a `magma_cube` or a `sulfur_cube` has the factor of its size. A larger
    slime thus touches water from a larger distance.
  - The box of a baby, of a pose and of the attribute `scale` counts in the same way
    (`client-entities.md`, CENTS-RIDE-012, `entity-physics.md`, PHY-BOX-003).
  - A boat, a raft, a minecart and an arrow have one size in each state. Their box has the dimensions
    of the type.

Provenance: `source_suggested`. Kind: client agreement. Confidence: medium. Experiment: E8.

### FLD-DET-002: In a fluid

- **Inputs:** the fluid box; the fluid cells that the fluid box overlaps.
- **Behavior:** at the moment of FLD-DET-004:
  1. The entity touches a fluid cell when the fluid box overlaps the block position. The surface
     must be at or above the bottom of the fluid box.
  2. The height of a cell is the distance from the bottom of the box of the entity to the surface.
     The fluid height of a fluid is the largest height of a cell that the entity touches. It is 0
     with no such cell.
  3. The entity is in a fluid when the fluid height of that fluid is more than 0.
- **Postconditions:**
  - The result does not change until the next fluid test of the entity.
  - An entity with no fluid box touches no fluid cell.
  - Make the fluid box larger by 1 on `x` and `z`. When a chunk that holds a block of this box is
    not loaded, the entity touches no fluid cell in this tick.
  - The vanilla client also reads the fluid count (`chunk-data.md`, CHD-SEC-001) of each section that
    this larger box overlaps. When no count is more than 0, the entity touches no fluid cell in this
    tick, although the cells hold a fluid. The player then walks and jumps as in air. With correct
    fluid counts, this test changes no result, so an implementation can test only the cells.
  - On the server, a chunk is loaded when its load is complete (FLD-DEV-001). On the client, a chunk
    is loaded when the client holds its data.
  - An entity that touches no fluid cell is in no fluid, and its eyes are in no fluid (FLD-EYE-001).
    No current pushes it (FLD-CUR-002). It keeps no result of the tick before.
  - An entity that enters water makes a splash, except in its first tick. It enters water when
    it is in water now, and it was not in water with its box or its eyes in the tick before.

Provenance: `source_suggested`. Kind: client agreement, and deviation for a chunk that is not complete
(FLD-DEV-001). Confidence: medium.

### FLD-DET-003: Path contact

- **Inputs:** the path of the entity in this tick; the fluid cells along it.
- **Behavior:** the test applies in the block effects step, after the entity moves. The entity has
  path contact with a fluid when its box touches a cell of that fluid in a cell that the walk of
  FLD-DET-005 visits. The cell counts from its bottom to its surface. The path has the parts of PHY-GRV-014. An
  overlap of `1.0E-7` or less is no contact.
- **Postconditions:**
  - Path contact and "in a fluid" are two tests. An entity can fall 3 blocks in one tick through
    a layer of lava. It has path contact with the lava, although it is in lava in no tick.
  - The ignition by lava and the extinguish by water use path contact (ENV-FIR-006, ENV-FIR-007).

Provenance: `source_suggested`. Kind: client agreement. Confidence: medium.

### FLD-DET-005: The walk

- **Inputs:** the position at the start of the segment; the current position; the box of the entity.
- **Behavior:** the walk serves each contact block and each fluid.
  1. The segment is straight. A mob has its move of this tick. For a player, a fluid uses one
     accepted move, and a contact block uses the accepted moves of this tick (FLD-DEV-002).
  2. The cells of the start box have the count 0. Each cell boundary that the leading corner of the
     box crosses adds 1 to the count.
  3. The walk visits each cell that the box covers at the counts 0 to 15.
  4. The walk also visits each cell of the end box.

Provenance: `source_suggested`. Kind: client agreement, and deviation for the order (FLD-DEV-002).
Confidence: medium.

### FLD-DET-004: Moment of the fluid test

- **Inputs:** the type of the entity; its position in its tick.
- **Behavior:** the server and the client use the same row:

| Type | Fluid test |
|------|------------|
| a living entity, a boat, a raft, `firework_rocket`, `area_effect_cloud`, `eye_of_ender`, `evoker_fangs`, `shulker_bullet`, `llama_spit`, `fishing_bobber`, `lightning_bolt`, `ominous_item_spawner`, `experience_orb` | in the base entity tick, before the entity moves |
| `item` | before the move and again after the move (IEN-MOV-006, steps 3 and 9) |
| `arrow`, `spectral_arrow`, `trident` | after the move; no test in the in-ground state |
| a thrown item and an accelerated projectile (`entity-physics.md`, PHY-ORD-005) | after the move |
| `tnt` | after the move, the drag and the ground rule of PHY-ORD-005 |
| each minecart type | after the move, as the last step of its tick |
| `falling_block`, `end_crystal`, `item_frame`, `glow_item_frame`, `painting`, `leash_knot`, `cushion`, `interaction`, `block_display`, `item_display`, `text_display`, `marker` | none |

- **Postconditions:**
  - A type with no fluid test is in no fluid, its eyes are in no fluid, and no current pushes it.
    This is true also when its box is full of water.
  - An entity is in no fluid before its first fluid test.
  - An entity that does not tick keeps its last result.
  - An arrow in the in-ground state keeps its last result. When the water around it goes, the arrow
    stays in water until it leaves the in-ground state.
  - An entity that falls into water is in water at the end of that tick only when its test is after
    the move. With a test before the move, it is in water one tick later.
- **Edge cases:** the water contact of a falling block (`falling-block.md`, FBK-TCK-003) and the path
  contact (FLD-DET-003) are other tests. They do not make the falling block an entity in water.

Provenance: `source_suggested`. Kind: client agreement. Confidence: medium. Experiment: E7.

### FLD-EYE-001: Eyes in a fluid

- **Inputs:** the position `(x, y, z)`; the eye height `e`; the cells that the entity touches
  (FLD-DET-002).
- **Behavior:** the eyes are in the fluid of a cell when all these conditions are true:
  1. The entity touches the cell.
  2. The cell is in the block column of `floor(x)` and `floor(z)`.
  3. The value `y + e` is at or above the bottom of the cell.
  4. The value `y + e` is at or below the bottom of the cell plus the surface height for the eyes
     (FLD-SURF-002).
- **Postconditions:**
  - The test has no offset below the eyes.
  - The fluid test computes this result together with FLD-DET-002, from the same position. The
    result does not change until the next fluid test.
  - When the entity touches no fluid cell, its eyes are in no fluid. This includes the case of a
    chunk that is not loaded (FLD-DET-002).
  - The test for the camera is a different test (CFOG-TYPE-001). It uses the position of the camera,
    and a point exactly at the surface of water is not in water.

Provenance: `source_suggested`. Kind: client agreement, and deviation for a chunk that is not complete
(FLD-DEV-001). Confidence: medium.

---

## 3. The current

### FLD-CUR-001: Flow vector of a fluid cell

- **Inputs:** a fluid cell with the level height `h`; its four horizontal neighbours; the cells
  below and above the neighbours.
- **Behavior:**
  1. Each neighbour in the horizontal direction `d` gives the vector `d · k`. The first row that
     applies gives `k`:

| The neighbour | `k` |
|---------------|-----|
| holds the same fluid with the level height `n` | `h − n` |
| holds a different fluid | 0 |
| is a block with the tag `blocks_fluid_flow` | 0 |
| has the same fluid in the cell below it, with the level height `n` | `h − (n − 0.8888889F)` |
| any other | 0 |

  2. Let `S` be the sum of the four vectors.
  3. When the fluid falls, and a wall is next to it, change `S` to `normalize(S) + (0, −6, 0)`. A
     wall is next to it when a neighbour, or the block above a neighbour, has a sturdy face on the
     side `d`. A block that holds the same fluid is no wall. The blocks `ice`, `frosted_ice` and
     `brittle_ice` are no walls.
  4. The flow vector is `normalize(S)`. A vector shorter than `1.0E-5F` normalizes to zero.
- **Postconditions:**
  - The flow vector has the length 1, or it is zero.
  - Water at the edge of a block flows over the edge, to the empty neighbour that has water below
    it.
  - Water that falls along a wall pulls an entity down.

Provenance: `source_suggested`. Kind: client agreement. Confidence: medium.

### FLD-CUR-002: Push of the current

- **Inputs:** the cells that the entity touches (FLD-DET-002); their flow vectors; `v`.
- **Behavior:** when the current pushes the entity, the fluid test changes `v`:
  1. For each fluid, visit the cells that the entity touches in ascending order of `x`, then `y`,
     then `z`. Let `f` be the largest height (FLD-DET-002) of the cells of this fluid that are
     visited until now. The cell adds its flow vector to the sum `S`. When `f` is less than 0.4, it
     adds its flow vector times `f`.
  2. When `|S|²` is less than `1.0E-5F`, the fluid gives no push.
  3. Else the push is `S / n` for a player, where `n` is the number of the cells. It is
     `normalize(S)` for each other entity. Multiply it by the current strength (section 0.4).
  4. Let `I` be the sum of the pushes of all fluids. Scale `I` to the length
     0.0045000000000000005 when two conditions are true. The value `(v.x + I.x)² + (v.z + I.z)²` is
     less than `9.0E-6`. The length of `I` is more than `1.0E-5F` and less than
     0.0045000000000000005.
  5. Add `I` to `v`.
- **Postconditions:** the current does not push these entities:

| Entity | Condition |
|--------|-----------|
| a player | the flight state is on |
| `cod`, `salmon`, `pufferfish`, `tropical_fish`, `tadpole`, `squid`, `glow_squid`, `dolphin`, `nautilus`, `zombie_nautilus`, `axolotl`, `frog`, `turtle` | always |
| `drowned` | it swims |
| an arrow | it is in the in-ground state (PRJ-FLT-003) |

- **Edge cases:** an item entity uses IEN-MOV-007 in place of this rule. A type with no fluid test
  (FLD-DET-004) gets no push.

Provenance: `source_suggested_black_box_confirmed` for the push of a player by water along `x`
(`fluid_motion_current`), `source_suggested` for all other cases. Kind: client agreement.
Confidence: medium.

---

## 4. The motion in water and in lava

The rules of this section replace the travel step of `entity-physics.md` for a living entity. They
apply when three conditions are true. The entity is in water or in lava. It is affected by fluids.
It cannot stand on the fluid at the block of its position (FLD-PHY-008). All other steps of
PHY-ORD-001 and PHY-ORD-002 stay.

### FLD-PHY-001: Fall distance in a fluid

- **Inputs:** the path contact with water (FLD-DET-003); the fluids that the entity is in
  (FLD-DET-002).
- **Behavior:** the fall multiplier of step 3 of PHY-FALL-001 is `0.0F` when the entity has path
  contact with water. Else it is the smallest fall multiplier of the fluids that the entity is in
  (section 0.4).
- **Postconditions:**
  - A fall into water of any depth gives no fall damage, at any speed.
  - The fall distance halves in each tick in lava.

Provenance: `source_suggested_black_box_confirmed` for a fall into water
(`fluid_air_drop_into_water`), `source_suggested` for lava. Kind: client agreement. Confidence:
medium.

### FLD-PHY-002: Travel step in water

- **Inputs:** the input vector; `v`; the effective gravity `g`; the on-ground flag; the sprint
  state; the attributes `water_movement_efficiency` and `movement_speed`; the effect
  `dolphins_grace`.
- **Behavior:** when the entity is in water:
  1. The horizontal drag `k` is `0.9F` in the sprint state, else `0.8F`. The acceleration `a` is
     `0.02F`.
  2. Let `q` be the attribute `water_movement_efficiency`. Halve `q` when the on-ground flag is
     false. When `q` is more than 0, change `k` to `k + (0.54600006F − k) · q`, and `a` to
     `a + (s − a) · q`. Here `s` is the speed that the attribute `movement_speed` gives.
  3. With the effect `dolphins_grace`, `k` is `0.96F`.
  4. Accelerate by the input vector with `a`. Then move by `v`.
  5. When the entity has a horizontal collision and is on a climbable block at the new position,
     set `v.y` to 0.2. The jump input does not count.
  6. Multiply `v.x` and `v.z` by `k`, and `v.y` by `0.8F`.
  7. Sink (FLD-PHY-004). Then climb out (FLD-PHY-005).

Provenance: `source_suggested_black_box_confirmed` for a player without attributes and effects
(`fluid_motion_walk_deep`), `source_suggested` for all other cases. Kind: client agreement.
Confidence: medium.

### FLD-PHY-003: Travel step in lava

- **Inputs:** the input vector; `v`; `g`; the fluid height of lava.
- **Behavior:** when the entity is in lava and not in water:
  1. Accelerate by the input vector with `0.02F`. Then move by `v`.
  2. When the fluid height of lava is more than the jump threshold, multiply `v` by `0.5F`.
  3. Else multiply `v.x` and `v.z` by `0.5F` and `v.y` by `0.8F`. Then sink (FLD-PHY-004).
  4. Subtract `g / 4` from `v.y`. Then climb out (FLD-PHY-005).

Provenance: `source_suggested`. Kind: client agreement. Confidence: medium.

### FLD-PHY-004: Sink

- **Inputs:** `g`; `v.y`; the value of `v.y` at the start of the travel step; the sprint state.
- **Behavior:** when `g` is not 0 and the sprint state is off:
  1. Set `v.y` to −0.003 when three conditions are true. The value of `v.y` at the start of the
     travel step is 0 or less. `|v.y − 0.005|` is 0.003 or more. `|v.y − g / 16|` is less than
     0.003.
  2. Else subtract `g / 16` from `v.y`.
- **Postconditions:** an entity in the sprint state does not sink.

Provenance: `source_suggested_black_box_confirmed` for step 2 (`fluid_motion_column_up`),
`source_suggested` for step 1. Kind: client agreement. Confidence: medium.

### FLD-PHY-005: Climb out of a fluid

- **Inputs:** `v` after the drag and the sink; the box after the move; the displacement `r` of the
  move; the horizontal collision flag; the jump input; the swim state; a passenger with control.
- **Behavior:** set `v.y` to `0.3F` when all these conditions are true:
  1. The entity has the jump input, or it swims, or a passenger controls it.
  2. The entity has a horizontal collision.
  3. The box, moved by `(v.x, v.y + 0.6F − r.y, v.z)`, touches no collider (PHY-COL-001) and
     overlaps no block position with a fluid.
- **Postconditions:**
  - A player that swims against a bank rises onto it.
  - Under the surface, a ledge does not lift the player, because the moved box is still in the
    fluid.

Provenance: `source_suggested_black_box_confirmed` for the jump input (`fluid_motion_ledge_bank`,
`fluid_motion_ledge_submerged`), `source_suggested` for the swim state and the passenger. Kind:
client agreement. Confidence: medium.

### FLD-PHY-006: Jump, sneak and float in a fluid

- **Inputs:** the jump input; the shift key of the own player; the on-ground flag; the fluid
  heights; the jump threshold.
- **Behavior:**
  1. In step 2 of PHY-INP-004, the fluid model has a fluid for the jump when a fluid height is more
     than the limit. The limit is the jump threshold on the ground, and 0.0 in all other cases. The
     jump adds `0.04F` to `v.y`. The jump delay does not change.
  2. The shift key subtracts `0.04F` from `v.y` before the jump step. This applies to the own player
     when it is in water and affected by fluids.
  3. A living entity with a passenger adds `0.04F` to `v.y` after the travel step when two
     conditions are true. Its type has the tag `can_float_while_ridden`. Its fluid height for the
     tag `entity_floatable` is more than the jump threshold.
- **Postconditions:** a player that stands in water of a depth of 0.4 or less jumps as on land.

Provenance: `source_suggested`. Kind: client agreement. Confidence: medium.

A mob whose flag `can_float` is false jumps in a fluid with more lift. When this rule selects the
fluid jump for such a mob, the jump adds 0.3 to `v.y`, not `0.04F`. This applies to each mob of that
kind. The flag is false for `zombie` and `zombified_piglin`.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium.

### FLD-PHY-007: Swim direction of a player

- **Inputs:** the swim state (POSE-SRV-003); the `y` component `u` of the unit look vector; the jump
  input; the block at `(floor(x), floor(y + 0.9), floor(z))`.
- **Behavior:** before the travel step, a player that swims and is not a passenger adds
  `(u − v.y) · w` to `v.y`. Here `w` is 0.085 when `u` is less than −0.2, else 0.06. The player
  does this when `u` is 0 or less, when it has the jump input, or when the block holds a fluid.
- **Postconditions:** a player that looks up without the jump input stops its rise at the
  surface.

Provenance: `source_suggested`. Kind: client agreement. Confidence: medium.

### FLD-PHY-008: Strider on lava

- **Inputs:** a `strider`; the lava cells below it.
- **Behavior:**
  1. A strider can stand on lava. No other entity stands on a fluid.
  2. A block `lava` that is a source has, for a strider, a collision shape. It is the full block
     area from the bottom of the cell to the height 0.5. The shape exists when two conditions are
     true. The bottom of the box of the strider is above the height `0.5 − 1.0E-5F` in the cell. The
     cell above holds no lava.
  3. When the block of its position holds lava, a strider uses the travel step on land.
  4. At the end of its tick, a strider in lava sets its on-ground flag to true when two conditions
     are true. The bottom of its box is above the height `0.5 − 1.0E-5F` in the block of its
     position. The block above that block holds no lava. Else it multiplies `v` by 0.5 and
     adds 0.05 to `v.y`.
  5. The fall distance of a strider in lava changes to 0.
- **Postconditions:** a strider walks on a lake of lava with its feet 0.5 below the top of the
  block. A strider deep in lava rises to that height.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium.

---

## 5. The bubble column

### FLD-BBL-001: Motion in a bubble column

- **Inputs:** a cell with `bubble_column` and its property `drag`; the path of the entity in this
  tick; the block above the cell.
- **Behavior:** in the block effects step:
  1. The cell acts on the entity when the path of the entity goes through the cell (PHY-GRV-014),
     and one of these conditions is true. The box at the end of the part of the path, made smaller
     by `1.0E-5F` on each side, overlaps the cell. Or that part is longer than 0.9999900000002526.
  2. The cell is the top of the column when the block above has an empty collision shape and
     holds no fluid.
  3. The row of the table changes `v.y`:

| `drag` | Cell | `v.y` of an entity | `v.y` of a projectile |
|--------|------|--------------------|-----------------------|
| `true` (down) | not the top | `max(−0.3, v.y − 0.03)` | `v.y − 0.03` |
| `true` (down) | the top | `max(−0.9, v.y − 0.03)` | `v.y − 0.03` |
| `false` (up) | not the top | `min(0.7, v.y + 0.06)` | `v.y + 0.06` |
| `false` (up) | the top | `min(1.8, v.y + 0.1)` | `v.y + 0.1` |

  4. A cell that is not the top also sets the fall distance to 0.
- **Postconditions:**
  - Each cell that acts in one tick changes `v.y` one time.
  - An `ender_pearl` uses the column of an entity, not the column of a projectile.
  - The column does nothing to a player with the flight state on, and nothing to an arrow in the
    in-ground state (PRJ-FLT-003).
  - The effect of the column on the air supply is ENV-AIR-002.

Provenance: `source_suggested_black_box_confirmed` for `drag` = `false` and a player
(`fluid_motion_column_up`), `source_suggested` for all other cases. Kind: client agreement.
Confidence: medium.

---

## 6. Out of scope

- The spread of a fluid and the blocks that make a bubble column.
- The swim state. `player-pose.md`, POSE-SRV-003, states it.
- The motion of a boat, a raft and a minecart in a fluid. This includes a boat on a bubble column.
- The motion of a mob type that swims in its own way. These are the types of FLD-CUR-002, and
  `guardian`, `elder_guardian`, `sulfur_cube`, `breeze`, `bee`, `magma_cube`, `polar_bear` and
  `skeleton_horse`. Each mob that cannot float also belongs to this group.
- The sound and the particles of the splash.

## 7. Known vanilla quirks

The vanilla client does these things for its own player. The rules keep them for client agreement,
as `entity-physics.md`, section 13, does.

| Rule | Quirk |
|------|-------|
| FLD-CUR-001 | The wall test uses the face of the block on the far side from the fluid, not the face that touches the fluid. |
| FLD-CUR-002 | In a fluid less than 0.4 deep, the push depends on the order of the cells. A cell uses the largest height of the cells before it. |

## 8. Experiments

The recorder of `tools/mcrs_minecraft_client_recorder` ran the experiments E1 to E6. The scenarios
`fluid_air` and `fluid_motion` give the blocks and the inputs of each step.

- **E1** (`fluid_motion_walk_deep`). Walk in water of the depth 9. The speed goes to 0.098 blocks in
  each tick, which is `0.0196 / (1 − 0.8)`. Without input, each tick keeps 0.8 of the speed
  (FLD-PHY-002).
- **E2** (`fluid_motion_ledge_submerged`). Hold jump against a ledge that is 1 block high and 9
  blocks below the surface. The rise starts with 0.035 in a tick and never reaches 0.3 (FLD-PHY-005,
  FLD-PHY-006).
- **E3** (`fluid_motion_ledge_bank`). Hold jump in a pool against its bank. When the player falls
  back to the surface against the bank, the next tick moves it up by 0.34. This is the lift 0.3 and
  the jump 0.04 (FLD-PHY-005, FLD-PHY-006).
- **E4** (`fluid_motion_current`). Stand with no input in a channel with the amounts 8 to 1. The
  rules FLD-CUR-001 and FLD-CUR-002 give each position within `1.0E-7` block for 160 ticks. The
  opposite order of the cells gives a difference of 0.28 block.
- **E5** (`fluid_motion_column_up`). Walk into a column of two cells that pushes up. The first tick
  in the column moves the player up by 0.155. This is 0.06 for the lower cell and 0.1 for the
  top, less 0.005 for the sink (FLD-BBL-001, FLD-PHY-004).
- **E6** (`fluid_air_drop_into_water`). Fall 21 blocks into water of the depth 1. The health does
  not change (FLD-PHY-001).

A script of `tools/vanilla-server` runs these experiments. It freezes the ticks, builds a pool of
water sources, summons one entity of each type with the entity tag `NoGravity`, and steps the ticks
one at a time. The entity predicate `is_in_water` gives the result after each step.

- **E7** (moment of the test). Three parts:
  1. Summon each type of FLD-DET-004 in the pool. After 2 ticks, each type of the last row is not in
     water, and each other type is in water.
  2. Summon the types above the pool with a velocity that moves them into the water in the first
     tick. After tick 1, `tnt`, `item`, `minecart`, `arrow`, `snowball` and `wind_charge` are in
     water. `experience_orb`, `oak_boat`, `armor_stand` and `firework_rocket` are not. They are in
     water after tick 2. `falling_block` is in water after no tick.
  3. Let an arrow stop in a block below water, and let another one stop in air. Then remove the
     water of the first arrow, and put water at the second. After 3 ticks, the first arrow is in
     water, and the second is not.
- **E8** (box of the test). Summon an entity next to a vertical face of the water, at the distance
  `d` from its centre to the face. The entity is in water when half of its width minus 0.001 is more
  than `d`. The size 0 slime changes between 0.2 and 0.3, and the size 3 slime between 1.0 and 1.08.
  The adult pig changes between 0.4 and 0.5, and the baby pig between 0.2 and 0.4. The `oak_boat`
  changes between 0.65 and 0.72 with the yaw 0, 45 and 90. The `minecart` changes between 0.45 and
  0.52, and the arrow between 0.2 and 0.3, with each yaw.

## 9. Unresolved

These rules have no result yet:

- FLD-SURF-002 and FLD-EYE-001: the box of a player extends 0.18 above its eyes. Thus, under a
  ceiling, the eyes cannot be between `8/9` and 1 in a source. The experiment needs the attribute
  `scale` at 0.25.
- FLD-DET-001: a player in a boat.
- FLD-DET-001 and FLD-DET-004: E7 and E8 have no fixture. The part of the client comes from the
  reference alone.
- FLD-CUR-001: the wall next to a fluid that falls, and the flow over an edge.
- FLD-PHY-002: the attribute `water_movement_efficiency` and the effect `dolphins_grace`.
- FLD-PHY-003, FLD-PHY-007 and FLD-PHY-008.
- FLD-BBL-001: a column that pulls down, a player with the flight state on, and a projectile.

## 10. Intentional deviations

### FLD-DEV-001: The contact with a fluid does not wait for a chunk

- **Rule:** FLD-DET-002, FLD-EYE-001.
- **Reference:** a chunk near the entity can be requested but not complete. The server then stops its
  tick until the load of that chunk is complete, and it uses the blocks of the chunk. Only a chunk
  that the server did not request is not loaded.
- **mcrs:** the tick does not wait. A chunk that is not complete is not loaded, also when the server
  requested it. The entity touches no fluid cell until the load is complete.
- **Reason:** a tick that waits for a chunk stops the game for each player of the server.
- **Visible to the client:** yes, for the ticks before the load is complete, for example after a
  teleport. The air supply of a player under water then increases and does not decrease.
- **Bug reference:** none.
- **Test:** a differential test compares the contact with a fluid only when the chunks near the
  entity are complete.

### FLD-DEV-002: The walk uses one straight segment

- **Rule:** FLD-DET-005.
- **Reference:** each move is one segment with the axis order of PHY-COL-002. The effects run in
  the order of the counts.
- **mcrs:** one straight segment with no axis order. For the contact blocks of a player, the
  accepted moves of one tick are one segment. The effects do not run in the order of the counts.
- **Reason:** the contacts of a tick then depend only on the positions at its start and its end. The
  number of moves that arrive in one tick does not change them.
- **Visible to the client:** yes, for a move that turns a corner. mcrs can find a contact that the
  game does not find, and the reverse.
- **Bug reference:** none.
- **Test:** a differential test compares only entities with one move on one axis in the tick.
