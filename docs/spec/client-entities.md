# Entities of the client: behavioural specification

| Field | Value |
|-------|-------|
| Version | see `assets/minecraft/version.json` |

This document states how the client keeps the state of an entity that the server sends. It
covers the lifecycle of the entity, its position and rotation, the interpolation of movement,
the body yaw, the walk accumulator, the hurt time and the death time. It states the velocity that
the client keeps. It also states how the client moves an item, a falling block, a primed TNT and
an experience orb between two updates of the server. It states the passengers of a vehicle that
`minecraft:set_passengers` sends. It also states the values
that the renderer (`client-entity-render.md`) and the Molang queries (`molang-queries.md`) read
in each frame.

## 0. Conventions

### 0.1 Terms

- **Tick**: one step of the client simulation. The client runs 20 ticks each second when the
  tick rate of the server is 20.
- **Frame**: one image that the client draws. Zero, one or more ticks occur between two frames.
- **Partial tick** (`pt`): the part of the current tick interval that has passed when the client
  draws a frame. `pt` is in the range `[0, 1)`. The `pt` of a stopped entity is 1 (CENTS-TIME-001,
  item 4).
- **Client entity**: the state that the client keeps for one entity id that the server added.
- **Living entity**: a client entity of a type that has health. Each mob is a living entity.
- **Mob**: a living entity with an AI on the server. The pig, the cow, the sheep, the chicken, the
  zombified piglin and the frog are mobs. A player is not a mob.
- **Simulated entity**: a client entity of the type `minecraft:item`, `minecraft:falling_block`,
  `minecraft:tnt` or `minecraft:experience_orb`. The client moves a simulated entity with its own
  step between two updates of the server (section 16).
- **Velocity**: the change of position in one tick that the client keeps for each client entity,
  in blocks, as three `f64` values. It is `(0, 0, 0)` until a packet sets it (CENTS-VEL-001).
- **Local player**: the player that the client controls. Each other client entity is non-local.
- **Yaw**: a horizontal angle in degrees. Yaw `0` faces +Z. Yaw `90` faces −X. The facing vector
  for yaw `y` and pitch `p` is `(−sin y · cos p, −sin p, cos y · cos p)`.
- **Pitch**: a vertical angle in degrees. A positive pitch looks down.
- **Byte angle**: an angle on the wire as one byte. The client reads the byte as a signed value
  `s` in `[−128, 127]`. The angle is `s · 360 / 256` degrees, in the range `[−180, 180)`.
- **Wrap**: `wrap(a)` gives the angle equal to `a` modulo 360 in the range `[−180, 180)`.
- **Angle interpolation**: `alerp(t, a, b) = a + t · wrap(b − a)`. It follows the shorter arc.
- **Linear interpolation**: `lerp(t, a, b) = a + t · (b − a)`.
- **Current value** and **previous value**: the client keeps two copies of each interpolated
  quantity. The previous value is the copy at the start of the last tick. The renderer
  interpolates from the previous value to the current value with `pt`.
- **Update interval**: the number of ticks between two position updates that the server sends
  for an entity type. The value of each type is in
  `crates/render/model/mcrs_minecraft_block_model/tests/fixtures/vanilla/entity_types.json`. It is 3 for the pig and
  the frog, and 2 for a player.
- **Entity clock** (`C`): `C = age + pt`, in ticks, with the age of CENTS-TIME-002 and the `pt` of
  the entity. The age counts only the ticks that the entity ran. Thus `C` keeps the value `age + 1`
  while the entity is stopped.
- **Stopped entity**: a client entity that did not tick in the latest client tick (CENTS-TIME-004).
  An entity that the client added after the latest client tick is not a stopped entity.
- **Scale** (`s`): the value of the attribute `minecraft:scale`, or 1 when the client has no value.
- **Entity box** and **eye height**: the current box and the current eye height of an entity.
  CENTS-RIDE-012 states both, with the type, the pose, the baby flag, the state and the scale. The
  box is centred on X and Z at the position, and its bottom is at the position.
- **Simulation distance**: the value `simulation_distance` of the login packet, in chunks.
- **Loaded chunk**: a chunk column for which the client received the chunk data, and which the
  client did not unload after that.
- **Ticking area**: a player is in the ticking area at each position. Each other client entity is
  in the ticking area when the chunk that contains its position is a loaded chunk. A frozen entity
  stays in the ticking area. CENTS-TIME-004 states which entities tick.
- **Vehicle** and **passenger**: when a client entity rides another client entity, the other
  entity is its vehicle, and the client entity is a passenger of that vehicle. A client entity has
  zero or one vehicle.
- **Passenger list**: the ordered list of the passengers of one vehicle. The index of a passenger
  is its place in this list, from 0.
- **Carry**: a vehicle carries an entity when the entity is its passenger, or a passenger of an
  entity that the vehicle carries.
- **Path**: the list of segments that an entity still has to travel in an interpolation. A
  segment has an end point (a position, a yaw and a pitch) and a weight in ticks.
- **Packet names**: this document names a packet by its identifier in
  `assets/mcrs/reports/packets.json`, for example `minecraft:add_entity`. A field name is a
  description of the field, not a name from the code of the game.

### 0.2 Provenance and confidence

The labels of `registry.md`, section 0.3, apply. The kinds of rule are those of `README.md`,
section "Semantics, not accidents". A rule that a capture artefact (below) confirms has the
label `source_suggested_black_box_confirmed` and cites the artefact. Each other rule has the
label `source_suggested` and an experiment.

Two capture artefacts exist for each scene of `tools/scenes/`. They are in
`crates/app/mcrs_minecraft_client/tests/fixtures/vanilla/frames/`:

- `<scene>.packets.json`: each entity packet that the client applied during the scene, in the
  order of application. The key `packet` is the packet identifier. The key `updates_before` is
  the number of entity updates of the client since the start of the scene. The packet applies
  before the next entity update. The other keys are the decoded fields of the packet.
- `<scene>.entity_ticks.json`: one row for each entity update in which at least one entity
  ticked. The key `update` is the number of the update. The key `entities` holds, for each
  entity that ticked, its state after the update.

| Key of a packet | Content |
|-----------------|---------|
| `entity` | the network id of the entity |
| `delta` | the wire delta: `form` (`single` or `stepped`), `units` (`[dx, dy, dz]`), or `steps` (each with `units` and `ticks`) and `start_immediately` |
| `path` | the decoded path: `form`, and `position` or `steps` (each with `position` and `ticks`) and `start_immediately` |
| `yaw`, `pitch`, `head_yaw` | angles in degrees, after the decode of the byte angle |
| `on_ground` | the on-ground flag |
| `values` | entity data: `index` and `value`, or `kind` `other` for a value that is not a number, a Boolean, a string or a registry entry |
| `slots` | equipment: `slot`, `item` and `count` |
| `event`, `damage_type`, `cause`, `direct_cause` | entity event and damage fields |
| `tick_rate`, `frozen`, `steps` | the tick rate packets (CENTS-TIME-003) |

| Key of an entity row | Content |
|----------------------|---------|
| `age` | the age (CENTS-TIME-002) |
| `position`, `previous_position` | the current and the previous position |
| `pitch`, `body_yaw`, `previous_body_yaw`, `head_yaw`, `previous_head_yaw` | angles in degrees |
| `walk_position`, `walk_speed` | the walk accumulator (CENTS-WALK-001) |
| `hurt_time`, `death_time` | CENTS-HURT-001 and CENTS-DEATH-002 |
| `on_ground` | the on-ground flag |
| `path_before_update`, `path_after_update` | `true` when the path is not empty before and after the update |

The rules of sections 11, 15, 16 and 17 cite the experiments of section 21 (`CENTS-E1` and the next
ones). These experiments use the same two artefacts. Their scenes are not in
`tools/scenes/`: section 21 gives the steps of each scene. An entity row of a simulated entity
has only the keys `age`, `position`, `previous_position`, `pitch`, `on_ground`,
`path_before_update` and `path_after_update`. No row has the velocity.

### 0.3 ID prefixes

| Prefix | Subject |
|--------|---------|
| `CENTS-TIME` | tick, partial tick and age |
| `CENTS-LIFE` | add and remove |
| `CENTS-MOVE` | position and rotation packets |
| `CENTS-ROT` | the limits of the rotation of a client entity |
| `CENTS-INTERP` | interpolation of position and rotation |
| `CENTS-HEAD` | head yaw |
| `CENTS-TICK` | the order of operations in one tick |
| `CENTS-BODY` | body yaw |
| `CENTS-WALK` | the walk accumulator |
| `CENTS-HURT` | hurt time |
| `CENTS-DEATH` | death time and removal |
| `CENTS-DATA` | entity data |
| `CENTS-EQUIP` | equipment |
| `CENTS-FLAG` | on ground and in water |
| `CENTS-FRAME` | the values of one frame |
| `CENTS-VEL` | the velocity of a client entity |
| `CENTS-SIM` | the step and the position updates of a simulated entity |
| `CENTS-RIDE` | vehicles, passengers and `minecraft:set_passengers` |
| `CENTS-DEV` | intentional deviations |
| `CENTS-QRK` | known vanilla quirks |

## 1. Time

### CENTS-TIME-001: Tick and partial tick

- **Inputs:** the tick rate of the server; the time of the frame.
- **Behavior:**
  1. The client applies all packets that arrived before a tick, in arrival order, before that
     tick.
  2. The client then ticks each client entity that ticks (CENTS-TIME-004) one time
     (CENTS-TICK-001).
  3. When the client draws a frame, `pt` is the part of the current tick interval that has
     passed.
  4. For a stopped entity, the frame uses `pt` = 1 in each value that it reads from the entity: the
     position, the angles, the walk values, the death time and the entity clock. The cause of the
     stop does not matter: a frozen world, a chunk that is not loaded, or a vehicle that does not
     tick.
  5. The camera uses the `pt` of the camera entity (`client-camera.md`, section 0.1) for each value
     that it reads from that entity.
  6. A pause of the local world does not stop an entity. `client-menu.md`, MENU-PAUSE-012, item 4,
     states the `pt` of a pause.
- **Postconditions:**
  - Each value that a frame reads is a function of the previous value, the current value and `pt`
    (CENTS-FRAME-001).
  - The image of a stopped entity stands still at its current values. Its age-driven animations
    stand still also.
  - No value jumps when an entity stops or ticks again. The frames before the stop approach the
    current values. The first tick after the stop starts from these values, and `C` continues from
    `age + 1`.

Provenance: `source_suggested`. Kind: semantic; deviation for item 4 when the world runs normally
(CENTS-DEV-004). Confidence: medium. Experiment: CENTS-E15 for items 4 and 5. For the other items,
spawn a pig with the tag `NoAI`. Teleport it 1 block east with `/tp`. Record frames at 240 Hz. The
pig moves over 3 ticks, and its frame position changes in each frame.

### CENTS-TIME-002: Age

- **Inputs:** a client entity.
- **Behavior:**
  1. The age is 0 when the client adds the entity.
  2. The age increases by 1 in each tick of the entity (CENTS-TICK-001, step 3).
- **Postconditions:** the frame age is the entity clock `C`. The query `life_time` is `C / 20`,
  in seconds. The query `delta_time` is the change of `C` since the previous frame of the entity,
  divided by 20.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: spawn a bat.
The wing animation of a new bat starts from the same phase each time.

### CENTS-TIME-003: Tick rate packets

- **Inputs:** the packets `minecraft:ticking_state` and `minecraft:ticking_step`.
- **Behavior:**
  1. `minecraft:ticking_state` is an `f32` tick rate, then a Boolean `frozen`.
  2. `minecraft:ticking_step` is a `VarInt` count of steps.
  3. The world runs normally in a client tick when it is not frozen, or when a step remains
     (`client-weather-time.md`, CWT-TIM-004). In a tick in which the world does not run
     normally, only these entities tick (`command-tick.md`, CMD-TICK-012): a player, an entity
     that a player rides directly or through other passengers, and each passenger of such an
     entity. The same decision gates the level time and the clocks.
  4. A count of steps lets the client run that number of ticks for all entities while the world
     is frozen. A new count replaces the count that remains. Singleplayer pause does not use a
     step.
  5. The tick speed `s` of CENTS-INTERP-002 is the tick rate divided by 20 when the tick rate
     is more than 20. Otherwise, `s` is 1.
- **Postconditions:** in `pig_walk`, each step of 1 tick gives one row of
  `pig_walk.entity_ticks.json`.

Provenance: `source_suggested_black_box_confirmed`, artefacts `pig_walk.packets.json` and
`pig_walk.entity_ticks.json` (section 0.2). `source_suggested` for the player and passenger
exception of item 3 and for the pause in item 4. Kind: wire for items 1 and 2, semantic for the
rest. Confidence: high.

### CENTS-TIME-004: Entities that tick

- **Inputs:** a client tick; each client entity, the local player included; the ticking area
  (section 0.1).
- **Behavior:**
  1. An entity that is not a passenger ticks when it is in the ticking area and CENTS-TIME-003,
     item 3, lets it tick.
  2. A passenger ticks only in the tick of its vehicle (CENTS-RIDE-007). When the vehicle does not
     tick, the passenger does not tick. This applies to each passenger, also to a player.
  3. Thus a player that is not a passenger ticks in each client tick. This includes a chunk that is
     not loaded and a frozen world. CENTS-TIME-005 states the exceptions for the local player.
  4. An entity that does not tick keeps its state: the position, the angles, the path, the velocity,
     the age, the walk accumulator, the hurt time and the death time. The client still applies each
     packet for the entity.
- **Postconditions:** the red overlay of a stopped entity shows until the entity ticks again and its
  hurt time reaches 0. An entity that stopped because of its chunk ticks again in the first client
  tick after the chunk arrives.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: CENTS-E15 (section
21).

### CENTS-TIME-005: Tick of the local player

- **Observer:** a player: the hurt tilt and the death roll of the image (`client-camera.md`,
  CCAM-LATER-003), and the model of the local player in third person.
- **Inputs:** a client tick; the local player.
- **Behavior:**
  1. The local player has its own age, walk accumulator, body yaw, hurt time and death time. In each
     tick of the local player, they change as sections 1 and 7 to 10 state.
  2. While the local player stands in a chunk that is not loaded, it ticks (CENTS-TIME-004, item 3).
     Its hurt time, its death time and its walk accumulator change as in a loaded chunk. Only its
     movement is different (`entity-physics.md`, PHY-GRV-020).
  3. When the local player dies in a chunk that is not loaded, the image rolls and the model falls as
     in a loaded chunk. The test of the simulation distance in CENTS-DEATH-002 always passes for the
     local player.
  4. While the local player rides a vehicle that ticks, it ticks also when its own chunk is not
     loaded (CENTS-RIDE-007, item 6).
  5. While the local player rides a vehicle that does not tick, it is a stopped entity. The camera
     position, the hurt tilt and the death roll then stand still. The look input still turns the
     camera (`client-camera.md`, CCAM-POSE-002).
  6. The local player does not tick during a load (`movement-checks.md`, MVC-PKT-012). An
     implementation can increase its age during a load.
  7. In the tick in which its death time reaches 20, the client removes the local player from the
     world. The next frame does not show its model. The local player does not tick again, and the
     camera keeps its place and its roll until the packet `minecraft:respawn`.
- **Postconditions:** after `minecraft:respawn`, the hurt time and the death time are 0. The image has
  no roll.

Provenance: `source_suggested`. Kind: semantic; unspecified for the age in item 6. Confidence: medium.
Experiment: CENTS-E15 (section 21).

---

## 2. Lifecycle

### CENTS-LIFE-001: Add an entity

- **Inputs:** the packet `minecraft:add_entity` with these fields: the entity id, the UUID, the
  entity type, the position, the velocity, the pitch, the yaw, the head yaw and the data value.
- **Behavior:**
  1. When the numeric id of the entity type is not in the entity type registry, the client
     ignores the packet.
  2. The client makes a client entity with the entity id and the UUID.
  3. The position is the position of the packet. The X and Z values are clamped to
     `[−3·10^7, 3·10^7]`.
  4. The yaw and the pitch are those of the packet, with the limits of CENTS-ROT-001, first row.
  5. For a living entity, the head yaw and the body yaw are both the head yaw of the packet.
  6. Each previous value is equal to its current value.
  7. The delta base (CENTS-MOVE-001) is the position of the packet.
  8. The entity data has the default value of each index (CENTS-DATA-001).
  9. Each equipment slot is empty (CENTS-EQUIP-001).
  10. The velocity is the velocity of the packet, for each entity type.
  11. For a simulated entity, CENTS-SIM-002 states how the client reads the data value.
- **Postconditions:** the first frame shows the entity at its position with no interpolation.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: summon a pig
with `Rotation:[90f,0f]` while you look at a different direction. The pig appears with its body
and its head to the west.

### CENTS-LIFE-002: Remove entities

- **Inputs:** the packet `minecraft:remove_entities` with a list of entity ids.
- **Behavior:** for each id of the list, the client removes the client entity with that id and
  all its state, its equipment included. The client ignores an id that has no client entity.
- **Postconditions:** the next frame does not show the removed entities.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: kill a pig.
The pig disappears in the frame after the remove packet.

---

## 3. Position and rotation packets

### CENTS-MOVE-001: Delta base and delta decoding

- **Inputs:** the delta base `B` of the entity; a delta `(dx, dy, dz)` of three `i16` values.
- **Behavior:**
  1. When `dx`, `dy` and `dz` are all 0, the decoded position is `B`.
  2. Otherwise, for each axis, a value of 0 keeps the axis of `B`.
  3. A value `d` that is not 0 gives `(round(B · 4096) + d) / 4096` for that axis. The
     function `round(x)` is `floor(x + 0.5)`. Thus a value halfway between two integers goes to
     the larger integer: `round(−2.5)` is `−2`.
- **Postconditions:** a stepped delta decodes each step from the decoded position of the
  step before it. The first step decodes from `B`.

Provenance: `source_suggested`. Kind: wire. Confidence: medium. Experiment: capture a move packet
of a pig. Decode it from the last position sync. The result matches the next position sync.

### CENTS-MOVE-005: Wire form of a delta and of a path

- **Inputs:** the bytes of a move packet or of a position sync.
- **Behavior:**
  1. A move packet with a delta has a `VarInt` properties field. Bit 0 is the on-ground flag.
     The bits from bit 1 are the step count `n`.
  2. When `n` is 0, the delta is linear: three `i16` values `dx`, `dy`, `dz` follow.
  3. When `n` is more than 0, the delta is stepped. A Boolean `start immediately` follows, then
     `n` steps. Each step is a `VarInt` tick count and three `i16` values.
  4. A path of a position sync starts with a `VarInt` kind: 0 is linear, 1 is stepped.
  5. A linear path is three `f64` values: the end position.
  6. A stepped path is a `VarInt` count, then that number of steps, then a Boolean
     `start immediately`. Each step is three `f64` values of a position and a `VarInt` tick
     count.
  7. The end position of a stepped path is the position of its last step. A stepped path of a
     position sync with a count of 0 has no end position: the packet is malformed, and the
     client handles it as each malformed packet (it disconnects).
  8. A server sends a stepped form for an entity that records its positions between two
     updates. Each step is one recorded position. The tick count of a step is the number of
     server ticks since the step before it, or since the previous update for the first step. A
     mob that moves smoothly gives one step with the tick count `N` in each update.
  9. A server sets `start immediately` to `true` when, since the previous update of the entity,
     the server gave the entity a sudden change of movement. Examples are knockback, a jump and
     a push. Otherwise the server sets it to `false`.
- **Postconditions:** a decoder reads the Boolean of a stepped delta before the steps, and the
  Boolean of a stepped path after the steps.

Provenance: `source_suggested`. Kind: wire. Confidence: high. Experiment: capture the packets of
`pig_walk` (section 0.2). Each move of the pig is a stepped delta with
one step of 3 ticks and `start_immediately` `false`. Hit the pig: the next stepped delta has
`start_immediately` `true`.

### CENTS-MOVE-002: Relative move packets

- **Inputs:** `minecraft:move_entity_pos`, `minecraft:move_entity_pos_rot` or
  `minecraft:move_entity_rot` for an entity id with a client entity.
- **Behavior:**
  1. A packet with a delta decodes a path from the delta base (CENTS-MOVE-001). A linear
     delta gives one position. A stepped delta gives a list of steps, each with a position
     and a tick count.
  2. The delta base becomes the end position of the path.
  3. A packet with a rotation gives a target yaw and a target pitch, each as a byte angle. The target
     has no limit (CENTS-ROT-001).
  4. The client starts an interpolation (CENTS-INTERP-001) with the path and the rotation.
     A packet without a delta gives no path. A packet without a rotation gives no rotation.
     For a simulated entity, CENTS-SIM-003 or CENTS-SIM-004 replaces this item.
  5. The on-ground flag becomes the on-ground flag of the packet.
  6. The packet does not change the velocity.
- **Postconditions:** the entity reaches the end of the path through the interpolation.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: lead a pig with
a carrot on a stick. Capture the packets. Each move packet starts a new interpolation.

### CENTS-MOVE-003: Position sync

- **Inputs:** `minecraft:entity_position_sync` with a path, a rotation (yaw and pitch), a head yaw and
  an on-ground flag.
- **Behavior:**
  1. The delta base becomes the end position of the path.
  2. Let `D²` be the squared Euclidean distance in three axes from the current position to the
     end position, as an `f64` value.
  3. The client snaps (CENTS-INTERP-003) to the end position and the rotation of the packet
     (CENTS-ROT-001) when the entity is not in the ticking area (section 0.1), or when `D²` > 4096. A
     distance of exactly 64 blocks does not snap. A frozen tick rate does not cause a snap: a
     frozen entity in the ticking area starts an interpolation, and the interpolation moves when
     the entity ticks again.
  4. Otherwise, the client starts an interpolation with the path and the rotation. For a
     simulated entity, CENTS-SIM-003 or CENTS-SIM-004 replaces this item.
  5. The on-ground flag becomes the flag of the packet.
  6. The packet does not change the velocity.
  7. The head yaw follows TRK-CLI-006 (`entity-tracking.md`).
- **Postconditions:** a position sync corrects the drift of the delta base. Item 3 applies to
  each non-local entity, living or simulated.

Provenance: `source_suggested`; item 3 `source_suggested_black_box_confirmed` (in the
`pig_walk` capture, a position sync arrives while the world is frozen, and
the pig keeps its position and its path). Kind: semantic. Confidence: high. Experiment: teleport
a pig by 100 blocks with `/tp`. The pig appears at the new place in the next frame, with no
movement between the two places.

### CENTS-MOVE-004: Teleport

- **Inputs:** the packet `minecraft:teleport_entity`: a position, a velocity, a yaw, a pitch, a
  set of relative axes and an on-ground flag.
- **Behavior:**
  1. The client computes the absolute values of the position, the velocity, the yaw and the
     pitch with steps 1 to 5 of `entity-physics.md`, PHY-SRV-010. The relative flags have the
     bits of `player_position` (`movement-checks.md`, MVC-PKT-020). The current velocity is the
     velocity of the entity. When the entity has an active interpolation, the current position,
     yaw and pitch are those of its target point `Z` (CENTS-INTERP-001, item 1; CENTS-SIM-004,
     item 2). Otherwise, they are the values of the entity. Thus:
     1. When the flag "rotate the velocity" is set, the client first rotates the current
        velocity. It rotates about the `x` axis by `f32(rad(Pi − Pi'))`, then about the `y` axis
        by `f32(rad(Ya − Ya'))`. `Ya` and `Pi` are the current yaw and pitch. `Ya'` is the
        absolute yaw, and `Pi'` is the absolute pitch after the clamp to `[−90, 90]`.
     2. On an axis with its velocity flag, the velocity is the current velocity of item 1.1 plus
        the velocity of the packet. On an axis without its velocity flag, the velocity is the
        velocity of the packet, and the rotation of item 1.1 has no effect on that axis.
  2. Let `D²` be the squared distance from the current position to the new position, as in
     CENTS-MOVE-003, item 2. When `D²` > 4096, the client sets the position, the yaw and the
     pitch to the new values. On an absolute position axis, the previous position becomes the new
     value. On a relative position axis, the previous position changes by the same amount as the
     position. The previous yaw and pitch follow the same rule, each with its own flag: without the
     flag, the previous angle becomes the new value. With the flag, the previous angle changes by the
     yaw or the pitch of the packet. The previous pitch is then clamped to `[−90, 90]`.
  3. Otherwise, the client starts an interpolation with the new position and rotation. For a
     simulated entity, CENTS-SIM-003 or CENTS-SIM-004 replaces this item.
  4. In both cases, the velocity becomes the absolute velocity of item 1.
  5. The on-ground flag becomes the flag of the packet.
- **Postconditions:** the teleport packet does not change the delta base. A relative axis keeps
  the movement between the previous and the current position, so a frame shows no jump on that
  axis. CENTS-ROT-002 states the result of a relative yaw or pitch.

Provenance: `source_suggested`; item 2 for absolute axes `source_suggested_black_box_confirmed`
by CENTS-E2 (section 21), with an item and an orb. Kind: semantic. Confidence:
medium. Experiment: teleport a pig by 2 blocks. The pig moves over 3 ticks. CENTS-E16 (section 21)
for the relative flags of the rotation in item 2.

### CENTS-ROT-001: Limits of the current, the target and the previous rotation

- **Inputs:** a yaw `y` and a pitch `p` that a packet, a snap or an interpolation gives to a client
  entity that is not the local player. `rem` is the remainder of `entity-physics.md`, PHY-ROT-001.
- **Behavior:** the table states what the client stores. "Limited" means `clamp(rem(p))`: the
  remainder comes first, then the clamp to `[−90, 90]`.

| Value | Yaw | Pitch |
|-------|-----|-------|
| the current rotation after `add_entity`, or after a snap (CENTS-INTERP-003) | `y` | limited |
| the current rotation after a step of an interpolation (CENTS-INTERP-002, CENTS-SIM-004) | `rem(y)` | limited |
| the current rotation after an update with no interpolation (CENTS-SIM-003) | `rem(y)` | limited |
| the target point `Z`, the end points of the path and the point `A` of an interpolation | `y` | `p`, with no limit |
| the previous rotation | the value that the current rotation had, thus with the same limits | the same |

- `teleport_entity` is different from the other packets in one point: its absolute pitch has the
  clamp of PHY-ROT-004 before the client uses it. Thus the pitch of its `Z` is in `[−90, 90]`. A
  `minecraft:entity_position_sync` and a byte angle have no such clamp, so they can give a `Z` with a
  pitch of 120.
- The interpolation computes with the values of `A`, not with the current rotation. For a `Z` with
  the pitch 120, the end of the interpolation gives the current pitch 90, and `Z` keeps 120.
- When `y` or `p` is not finite, the entity keeps its current angle. The position of the packet
  applies.
- **Postconditions:** each current pitch and each previous pitch is in `[−90, 90]`. A frame draws no
  other pitch. No limit applies to a head yaw or a body yaw.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: CENTS-E16 (section
21). No vanilla server sends a pitch out of `[−90, 90]`.

### CENTS-ROT-002: The base of a relative yaw or pitch

- **Inputs:** `minecraft:teleport_entity` with the yaw flag or the pitch flag, and a yaw or a pitch
  change.
- **Behavior:**
  1. When the entity has an active interpolation, the base is the yaw or the pitch of `Z`, with no
     limit (CENTS-ROT-001). Otherwise, the base is the current yaw or pitch of the entity.
  2. The new yaw is the base plus the change. The new pitch is the base plus the change, clamped to
     `[−90, 90]`. The clamp comes after the sum (PHY-ROT-004).
- **Postconditions:** the table shows a relative pitch of −40 after a packet with the pitch 120.

| State of the entity | Base | New pitch |
|---------------------|------|-----------|
| no active interpolation: the current pitch is 90 | 90 | 50 |
| an active interpolation to a `Z` with the pitch 120 | 120 | 80 |

- A current pitch of 120 does not exist (CENTS-ROT-001). Thus the second row occurs only while the
  interpolation runs.

Provenance: `source_suggested`. Kind: client agreement. Confidence: medium. Experiment: CENTS-E16
(section 21).

---

## 4. Interpolation

The client does not move a non-local living entity with its velocity. It moves the entity only
along the interpolation of this section. CENTS-VEL-002 states how its velocity changes. A
simulated entity does not use this section: section 16 states its movement.

### CENTS-INTERP-001: The path after a start

- **Inputs:** a start of an interpolation (CENTS-MOVE-002 to CENTS-MOVE-004): an optional path
  of the packet with its Boolean `start immediately`, an optional target yaw `y` and target
  pitch `p`; the interpolation length `N` of the entity type; the path of the entity, which can
  be empty; the end point `Z` of the last start. Before the first start, `Z` is the position
  `(0, 0, 0)` with yaw 0 and pitch 0. The interpolation is active while the remaining time `T`
  is more than 0.
- **Behavior:**
  1. The reference point is `Z` when the interpolation is active. Otherwise, it is the current
     position, yaw and pitch of the entity. The values `y`, `p`, `Z`, `A` and the end points have no
     limit (CENTS-ROT-001). A missing packet path is a linear path to the
     position of the reference point. A missing rotation is the yaw and the pitch of the
     reference point.
  2. When `N` is 0, the client snaps (CENTS-INTERP-003) to the end of the packet path, `y` and
     `p`, and the path becomes empty with `T` = 0 and `W` = 0. `Z` keeps its value.
  3. When the interpolation is active, and `Z` is equal to the end position of the packet
     path, `y` and `p`, the start changes nothing.
  4. When the packet path is stepped and its `start immediately` is `true`, the path becomes
     empty, with `T` = 0 and the total weight `W` = 0. `Z` keeps its value.
  5. When the interpolation is not active, the point `A` becomes the current position, yaw and
     pitch of the entity.
  6. The start adds segments to the end of the path, and adds the weight of each segment to
     `W`:
     - when the end position of the packet path is equal to the position of `Z`, one segment
       to that position, `y` and `p`, with the weight `N`;
     - otherwise, for a linear packet path, one segment to its end position, `y` and `p`, with
       the weight `N`;
     - otherwise, for a stepped packet path, one segment for each step, with the weight of its
       tick count. When `y` and `p` are equal to the yaw and the pitch of `Z`, each segment has
       `y` and `p`. Otherwise, the segment of step `i` has the yaw
       `alerp(aᵢ, yaw of Z, y)` and the pitch `lerp(aᵢ, pitch of Z, p)`, with `aᵢ = Sᵢ / S`.
       `Sᵢ` is the sum of the tick counts of the steps up to and including step `i`. `S` is the
       sum of all tick counts. When `S` is 0, `aᵢ` is 1.
  7. `Z` becomes the end position of the packet path, `y` and `p`. `T` becomes `N`.
- **Postconditions:** the end point of the path is `Z`. Each start gives the path that remains
  `N` ticks, whatever the weight that remains. Note that `Z` keeps its value when the path
  becomes empty. Item 6 compares with that old value.

CENTS-INTERP-005 gives the interpolation length `N` of each entity type.
`T` and `W` are `f32` values. The value `aᵢ = 1` for `S` = 0 is a `design` choice: the
reference divides 0 by 0 there. No vanilla server sends such a path.

Provenance: `source_suggested`. Kind: semantic. Confidence: high. Experiment:
replay `pig_walk.packets.json` with this rule and
CENTS-INTERP-002. Each position of `pig_walk.entity_ticks.json` matches within `1e-6` block. The
first packet of the pig is a move with a zero delta. It adds a segment of 3 ticks that does not
move the pig.

### CENTS-INTERP-002: Movement along the path

- **Inputs:** the point `A`, the path, the remaining time `T` and the total weight `W` of the
  interpolation; the tick speed `s` (CENTS-TIME-003). `T`, `W`, `d` and `a` are `f32` values.
- **Behavior:** in each tick of the entity:
  1. When the interpolation is not active, the path becomes empty and `W` becomes 0. The tick
     does not do the steps that follow.
  2. The client applies CENTS-INTERP-004.
  3. Let `d = s · W / T`. `W` becomes `W − d`. `T` becomes `T − s`.
  4. While a segment remains, let `L` be the weight of the first segment and `E` its end point:
     - when `d` is less than `L`: let `a = d / L`. When `a` is more than 0, the position of `A`
       becomes `lerp(a, position of A, position of E)`, the yaw of `A` becomes
       `alerp(a, yaw of A, yaw of E)`, and the pitch of `A` becomes
       `lerp(a, pitch of A, pitch of E)`. The weight of the segment becomes `L − d`. Stop.
     - otherwise: `d` becomes `d − L`, `A` becomes `E`, and the client removes the segment.
  5. When no segment remains after step 4, the path becomes empty, with `T` = 0 and `W` = 0.
  6. The position of the entity becomes that of `A`. The yaw becomes `rem` of the yaw of `A`, and the
     pitch becomes the limited pitch of `A` (CENTS-ROT-001). `A` keeps its own yaw and pitch.
- **Postconditions:** with no other start, and `s` = 1, a linear move from the position `P₀` to
  `P₁` gives the position `lerp(k / N, P₀, P₁)` at the end of tick `k`, for `k` = 1 to `N`. A
  start during an active interpolation adds its segments after the segments that remain. The
  next `N` ticks then spread all the remaining weight evenly.

Provenance: `source_suggested`. Kind: semantic. Confidence: high. Experiment: as
for CENTS-INTERP-001.

### CENTS-INTERP-003: Snap

- **Inputs:** a position, a yaw and a pitch.
- **Behavior:**
  1. The current position, yaw and pitch become the new values. The pitch has the limit of
     CENTS-ROT-001.
  2. The previous position, yaw and pitch become the same values.
  3. A snap of CENTS-MOVE-003 or CENTS-MOVE-004 does not change the path. When the entity
     ticks with an active path, CENTS-INTERP-004 moves the rest of the path by the change.
     Only the snap of CENTS-INTERP-001, item 2, and a start with `start immediately` (item 4)
     empty the path.
- **Postconditions:** the next frame shows the entity at the new position with no
  interpolation between frames.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: as for
CENTS-MOVE-003.

### CENTS-INTERP-004: Movement from other causes

- **Inputs:** an active interpolation; a change `Δ` of the position of the entity, and a change
  of its yaw and pitch, from a cause other than the interpolation. The client measures each
  change from the position, the yaw and the pitch that the entity had at the end of the last
  start or step of the interpolation.
- **Behavior:**
  1. When `|Δ|²` > `1e-5`, and the bounding box at `Z` moved by `Δ` has no collision, `Z`, all
     end points of the path that remain, and the point `A` move by `Δ`.
  2. The yaw and the pitch of `Z`, of all end points of the path that remain, and of `A` change
     by the change of the yaw and the pitch. The client measures the change from the limited values of
     the entity. The sum has no limit. This item has no threshold and no collision test.
- **Postconditions:** a snap or a teleport during an interpolation moves the rest of the path
  with the entity.

Provenance: `source_suggested`. Kind: semantic. Confidence: low. Experiment: during an
interpolation of a pig, send a teleport of the same pig by 1 block up. The pig ends the
interpolation 1 block higher than the target of the earlier packet.
 CENTS-DEV-001 applies to the collision test.

### CENTS-INTERP-005: The interpolation length of each type

- **Inputs:** the type of a client entity; for a display, its entity data.
- **Behavior:** the interpolation length `N` of CENTS-INTERP-001 is:

  | Types | `N` |
  |-------|-----|
  | each living entity type except `player` and `shulker`, for example a mob and `armor_stand` | the update interval of the type |
  | `player` | 3 |
  | `shulker` | 0 |
  | each boat type and each raft type | 3 |
  | each minecart type, while the experimental movement of minecarts is off | 3 |
  | `fishing_bobber` | 3 |
  | `block_display`, `item_display` and `text_display` | the value of the entity data entry of the teleport duration; 0 until the client receives a value |

  A type that the table does not give has no interpolation, except a minecart while the
  experimental movement of minecarts is on and `experience_orb`. A position packet of a type with
  no interpolation moves the entity at once, as a snap (CENTS-INTERP-003). This document does not
  state `N` for the two excepted types (CENTS-SIM-004).
- **Postconditions:** for a player, `N` is 3, although its update interval is 2.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: CENTS-E8.

---

## 5. Head yaw

### CENTS-HEAD-001: Head yaw packet

- **Inputs:** `minecraft:rotate_head` with a head yaw `h` as a byte angle, for a living entity;
  the head yaw `H₀` of the entity when the packet arrives.
- **Behavior:**
  1. At the end of tick `k` after the packet, for `k` = 1, 2 and 3, the head yaw is
     `alerp(k / 3, H₀, h)`, when no other cause changes the head yaw.
  2. A new packet before the end restarts the rule from the head yaw at that time.
  3. The head yaw changes in step 7 of CENTS-TICK-001.
  4. The head yaw of `minecraft:entity_position_sync` starts the same 3-tick rule, for an entity that
     the local player does not control (TRK-CLI-006 in `entity-tracking.md`).
- **Postconditions:** the head yaw reaches `h` after 3 ticks.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: stand near a pig
that looks at you. Walk around the pig. Record the head yaw. Each change takes 3 ticks.

---

## 6. The tick of an entity

### CENTS-TICK-001: Order of operations in one tick

- **Inputs:** a living entity that ticks (CENTS-TIME-004).
- **Behavior:** in each tick, the client does these steps in this order:
  1. The previous position, yaw and pitch become the current values.
  2. The client does one step of the interpolation (CENTS-INTERP-002). The step occurs in each
     tick, also when the interpolation is not active: then item 1 of CENTS-INTERP-002 empties
     the path. A path can keep a segment after `T` reaches 0, because `T`, `W` and `d` are
     `f32` values. After the step, the velocity changes as CENTS-VEL-002 states.
  3. The age increases by 1. Then the client does the fluid test (CENTS-FLAG-002).
  4. When the hurt time is more than 0, it decreases by 1 (CENTS-HURT-001).
  5. When the entity is dying, the death time changes (CENTS-DEATH-002).
  6. The previous head yaw and the previous body yaw become the current values.
  7. The head yaw does one step (CENTS-HEAD-001).
  8. The walk accumulator updates (CENTS-WALK-001).
  9. The body yaw updates (CENTS-BODY-001 for a mob, CENTS-BODY-002 for another living entity).
  10. Each previous angle changes by a multiple of 360 so that the current value minus the
      previous value is in `[−180, 180)`.
- **Postconditions:** the movement of step 2 is the input of steps 8 and 9.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: compare the walk
speed of a pig in a frame capture with a model that uses this order. A different order changes
the leg phase by one tick.

---

## 7. Body yaw

### CENTS-BODY-001: Body yaw of a mob

- **Inputs:** a mob; its yaw, head yaw and body yaw after step 7 of CENTS-TICK-001; the movement
  `(dx, dz)` of step 2 of CENTS-TICK-001; the head limit `L`. `L` is the
  head yaw limit of the type (`mob-goals.md`, GOAL-CTL-011).
- **Behavior:** "`a` stays within `m` of `t`" means: when `wrap(t − a)` is in `[−m, m]`, `a`
  does not change; otherwise `a` becomes the angle at the distance `m` from `t`, on the side of
  `a`. A turn tick is a tick in which item 1 or item 2 applies. The turn head yaw is the head
  yaw after the last turn tick. It is 0 when the client adds the mob.
  1. In a tick with `dx² + dz²` > `2.5e-7`, the body yaw becomes the yaw. Then the head yaw stays
     within `L` of the body yaw.
  2. In a tick with no such movement, when `|head yaw − turn head yaw|` > 15, with no wrap, the
     body yaw stays within `L` of the head yaw.
  3. In tick `n` after the last turn tick (`n` = 1, 2, …), with no movement and no item 2:
     - for `n` ≤ 10, the body yaw does not change;
     - for `n` > 10, the body yaw stays within `L · (1 − f)` of the head yaw, with
       `f = min(1, (n − 10) / 10)`.
  4. Items 2 and 3 do not apply when the mob carries a mob as a passenger.
- **Postconditions:** a mob that stands still with a stable head turns its body to its head
  between tick 11 and tick 20 after the last turn tick. From tick 20, the body yaw is equal
  to the head yaw.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: give a pig the
tag `NoAI`. Turn its head with a head yaw packet from a test server, then stop. The body
follows the head between tick 11 and tick 20. No capture scene turns a head yet; a new scene
can add the case to the artefacts of section 0.2.

### CENTS-BODY-002: Body yaw of another living entity

- **Inputs:** a living entity that is not a mob; its yaw, body yaw and movement `(dx, dz)`.
- **Behavior:**
  1. Let the target be the body yaw.
  2. When `dx² + dz²` > `0.0025`, let `w = atan2(dz, dx)` in degrees `− 90`. When
     `|wrap(yaw) − w|` is more than 95 and less than 265, the target is `w − 180`. Otherwise, it
     is `w`.
  3. When the entity swings an arm, the target is the yaw.
  4. The body yaw increases by `0.3 · wrap(target − body yaw)`.
  5. Let `h = wrap(yaw − body yaw)`. When `|h|` > 50, the body yaw increases by
     `h − sign(h) · 50`.
- **Postconditions:** the body follows the direction of movement, and stays in 50 degrees of
  the yaw.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: watch another
player that walks backward. The body faces the yaw, not the direction of movement.

---

## 8. Walk accumulator

### CENTS-WALK-001: Update of the walk accumulator

- **Inputs:** a living entity; the movement `(dx, dy, dz)` of step 2 of CENTS-TICK-001; the
  speed `v`, the previous speed `v₀`, the position `x` and the scale `k` of the accumulator.
  `v`, `v₀` and `x` are 0 when the client adds the entity.
- **Behavior:**
  1. When the entity is a passenger, or it is not alive, `v₀`, `v` and `x` become 0. The update
     stops.
  2. Let `d = sqrt(dx² + dz²)`. An entity type that moves in all directions in the air uses
     `sqrt(dx² + dy² + dz²)`. The mob document states the type.
  3. Let the target be `min(4 · d, 1)`. A mob document can give another target.
  4. `v₀` becomes `v`. Then `v` becomes `v + (target − v) · 0.4`.
  5. `x` becomes `x + v`.
  6. `k` becomes 3 when the entity is a baby. Otherwise, `k` becomes 1.
- **Postconditions:** `v` approaches the target with the factor 0.4 in each tick.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: lead a pig in a
straight line at a constant speed. The leg swing reaches a constant amplitude after about 10
ticks.

### CENTS-WALK-002: Walk values in a frame

- **Inputs:** `v`, `v₀`, `x` and `k` of CENTS-WALK-001; `pt`.
- **Behavior:**
  1. When the entity is a passenger, or it is not alive, both values are 0.
  2. Otherwise, the walk position is `(x − v · (1 − pt)) · k`.
  3. The walk speed is `min(lerp(pt, v₀, v), 1)`.
- **Postconditions:** the query `modified_distance_moved` is the walk position. The query
  `modified_move_speed` is the walk speed. The walk speed is at most 1, also after a hurt
  (CENTS-HURT-001).

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: hit a pig that
stands still. Its legs swing for a few ticks.

---

## 9. Hurt time

### CENTS-HURT-001: Hurt time

- **Inputs:** a living entity; its hurt time. The hurt time is 0 when the client adds it.
- **Behavior:**
  1. The packet `minecraft:damage_event` sets the hurt time to 10, and sets the walk speed `v`
     to 1.5. It does not change `v₀`.
  2. The packet `minecraft:hurt_animation` sets the hurt time to 10. It does not change the walk
     accumulator.
  3. In each tick, a hurt time more than 0 decreases by 1 (CENTS-TICK-001, step 4).
- **Postconditions:** the hurt time is `max(0, 10 − (age − A))`, with `A` the age at the last
  packet of items 1 and 2. This is a difference of entity clocks. The query `hurt_time` is the hurt time. The red overlay
  (`client-entity-render.md`, CEREN-SURF-004) shows while the hurt time is more than 0.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: hit a pig. The
red tint lasts 10 ticks.

### CENTS-HURT-002: Fields of the damage and hurt packets

- **Inputs:** the bytes of the packets. The client does not decode these packets yet.
- **Behavior:**
  1. `minecraft:damage_event` has these fields in this order: the entity id (`VarInt`); the
     damage type (`VarInt`, a numeric id of the registry `damage_type`); the cause entity id
     (`VarInt`, the id plus 1, where 0 means none); the direct entity id (`VarInt`, the same
     encoding); an optional source position (a Boolean, then three `f64` values when it is
     true).
  2. `minecraft:hurt_animation` has these fields: the entity id (`VarInt`); the yaw of the hurt
     direction (`f32`, in degrees).
  3. The client uses only the entity id for the rules of this document.
- **Postconditions:** the server sends the damage event to each client that tracks the entity.
  The server sends the hurt animation only to a player about itself.

Provenance: `source_suggested`. Kind: wire. Confidence: medium. Experiment: capture the packets
when a player hits a pig. Decode them with these fields. The packet length matches.

---

## 10. Death

### CENTS-DEATH-001: Dying

- **Inputs:** a living entity; its health (CENTS-DATA-002, index 9).
- **Behavior:**
  1. The entity is dying when its health is 0 or less.
  2. The entity event `3` sets the health of the client entity to 0.
  3. The entity is alive when it is not removed and its health is more than 0.
- **Postconditions:** the query `is_alive` is 1 when the entity is alive. Otherwise, it is 0.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: kill a pig. The
pig turns red and falls on its side.

### CENTS-DEATH-002: Death time

- **Inputs:** a dying entity; its death time, which is 0 when the client adds it.
- **Behavior:** in each tick, when the entity is in the simulation distance, the death time
  increases by 1. The simulation distance uses the chessboard distance in chunks from the chunk
  of the local player.
- **Postconditions:** the frame death time is `death time + pt` when the death time is more than
  0. Otherwise, it is 0. The query `death_ticks` is the frame death time. While the entity stays
  in the simulation distance, the frame death time is `C − A`, with `A` the age when the entity
  became dying. The frame death time is 0 while `C − A` is less than 1.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: kill a pig.
Record the tilt of the body in each frame. The tilt follows CEREN-PLACE-003 from the first tick.

### CENTS-DEATH-003: End of the death

- **Inputs:** the entity event `60`; the remove packet.
- **Behavior:**
  1. The server removes a dying entity when its death time reaches 20. Before that, it sends the
     entity event `60`.
  2. The entity event `60` makes 20 poof particles at the entity. The particles are out of
     scope.
  3. The remove packet removes the entity (CENTS-LIFE-002).
- **Postconditions:** the client does not remove a non-local dying entity without the remove packet.
  CENTS-TIME-005, item 7, states the end of the death of the local player.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: kill a pig with
the server at tick rate 20. The pig disappears 20 ticks after its health becomes 0.

---

## 11. Entity data

### CENTS-DATA-001: Storage of entity data

- **Inputs:** `minecraft:set_entity_data` with an entity id and a list of entries. Each entry
  has an index, a type and a value.
- **Behavior:**
  1. The client stores the value of each entry at its index for the client entity.
  2. An index that the packet does not contain keeps its value.
  3. Each index has a default value before the first packet. The default values are in
     CENTS-DATA-002 and in the mob documents.
- **Postconditions:** a renderer reads the last value of each index.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: name a pig with
a name tag. Then make it invisible with an effect. The name stays.

### CENTS-DATA-002: Indices that each living entity has

- **Inputs:** the entity data of a living entity.
- **Behavior:** the renderer and the queries read these indices:

| Index | Type | Default | Meaning |
|-------|------|---------|---------|
| 0 | byte | 0 | shared flags: bit 0 on fire; bit 1 crouching; bit 3 sprinting; bit 4 swimming; bit 5 invisible; bit 6 glowing; bit 7 fall flying |
| 2 | optional text | absent | custom name |
| 3 | Boolean | false | custom name always visible |
| 6 | pose | standing | pose |
| 7 | `VarInt` | 0 | ticks frozen |
| 8 | byte | 0 | living flags |
| 9 | `f32` | 1.0 | health |
| 15 | byte | 0 | mob flags: bit 0 no AI; bit 1 left handed; bit 2 aggressive. Only a mob has it. The armor stand has its own flags at this index (CENTS-DATA-005) |
| 16 | Boolean | false | baby. Only an ageable mob has it. CENTS-DATA-004 gives the baby flag of each type |
| 17 | Boolean | false | age locked. Only an ageable mob has it |

- **Postconditions:** the mob documents and CENTS-DATA-007 give the indices from 18 for each type.

Provenance: `source_suggested`. Kind: wire. Confidence: medium. Experiment: capture the set
entity data packet of a baby pig with a custom name. The indices 2, 3 and 16 have these types.

### CENTS-DATA-003: Values derived from entity data

- **Inputs:** the entity data of CENTS-DATA-002; the entity type.
- **Behavior:**
  1. The entity is on fire when bit 0 of index 0 is set and the type is not fire immune. The
     mob document states when a type is fire immune. The zombified piglin is fire immune
     (`entity_types.json`). The pig, the cow, the sheep, the chicken and the frog are not fire
     immune.
  2. The entity is invisible when bit 5 of index 0 is set.
  3. The entity glows when bit 6 of index 0 is set.
  4. The entity is fully frozen when index 7 is 140 or more.
  5. The entity is a baby when its baby flag (CENTS-DATA-004) is true.
  6. The scale is the value of the attribute `minecraft:scale` from the attributes packet. It
     is 1 before the first attributes packet. Let `b` be the base value of the packet. Let
     `b′` be `b` plus the amount of each modifier with the operation `add_value`. The value is
     `b′ + b′ · (sum of the amounts with the operation add_multiplied_base)`, then multiplied by
     `1 + amount` for each modifier with the operation `add_multiplied_total`. The client then
     clamps the value to `[0.0625, 16]`. A NaN value becomes 0.0625.
- **Postconditions:** the queries `is_on_fire`, `is_invisible`, `is_baby`, `is_sneaking`,
  `is_sprinting`, `is_swimming`, `pose` and `model_scale` read these values.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: set a pig on
fire with a fire aspect sword. The client shows the fire while bit 0 is set.

### CENTS-DATA-004: Baby flag of each type

- **Inputs:** the type of a living entity; its entity data.
- **Behavior:**
  1. The table below gives the entry that holds the baby flag of each type. The entity is a baby
     when its baby flag is set. The serializer ids are those of `entity-tracking.md`, TRK-DATA-001.
  2. `frog`, `parrot`, `slime`, `magma_cube`, `camel_husk` and `zombie_nautilus` are ageable mobs,
     but they are never babies. The client ignores their index 16 for the baby flag. A vanilla
     server never sets it.
  3. Each type that the table does not list has no baby flag. It is never a baby.

| Types | Index | Type (serializer) | Default | Baby flag |
|-------|-------|-------------------|---------|-----------|
| each ageable mob, except the types of item 2 | 16 | Boolean (8) | false | the value |
| `zombie`, `husk`, `drowned`, `frostbite`, `zombie_villager`, `zombified_piglin` | 16 | Boolean (8) | false | the value |
| `zoglin` | 16 | Boolean (8) | false | the value |
| `piglin` | 17 | Boolean (8) | false | the value |
| `armor_stand` | 15 | byte (0) | 0 | bit `0x01` (CENTS-DATA-005) |

- **Postconditions:**
  - Index 16 of a `piglin` and of a `piglin_brute` is a Boolean, the immunity to zombification. It
    does not make the entity a baby. A `piglin_brute` has no baby flag.
  - A baby piglin has the entry 17 set to true. It has the baby box of CENTS-RIDE-010.

Provenance: `source_suggested_black_box_confirmed` for the table (CENTS-E14 shows the entry of a
baby of each listed type except the ageable mobs, and CENTS-E13 shows the seat of a baby piglin);
`source_suggested` for item 2. Kind: wire. Confidence: high.

### CENTS-DATA-005: Flags of an armor stand

- **Inputs:** the entry 15 of an `armor_stand`: a byte (serializer 0) with the default 0.
- **Behavior:**
  1. Bit `0x01` is the small flag. Bit `0x10` is the marker flag.
  2. The small flag is the baby flag of the armor stand (CENTS-DATA-004).
  3. For the box, the marker flag has priority over the small flag. An armor stand with both flags
     has the box of the marker flag (CENTS-RIDE-009, "Special boxes").
  4. The other bits do not change the box.
  5. An armor stand is not a mob. Its entry 15 is not the mob flags of CENTS-DATA-002.
- **Postconditions:** a small armor stand has the box `0.25f × 0.9875f`, the eye height `0.9875f` and
  the passenger point `(0, 0.9875f, 0)`. Its vehicle point is `(0, 0, 0)`. The eye height is not the
  product of the adult eye height and 0.5. SED-ARM-004 of `still-entity-data.md` states the scale of
  the model.

Provenance: `source_suggested_black_box_confirmed`. Kind: wire for items 1 and 5; semantic for
items 2 to 4. Confidence: high. CENTS-E14 shows the value 1 for `Small:1b` and the value 16 for
`Marker:1b`. CENTS-E13 shows the seats of a small, a marker, and a small marker armor stand.
CENTS-E19 shows the box and the eye height of a small armor stand.

### CENTS-DATA-006: Size of an interaction

- **Inputs:** the entity data of a `minecraft:interaction`; each `minecraft:set_entity_data` for
  the entity since its add.
- **Behavior:**
  1. Indices 0 to 7 are the base entries of each entity (`entity-tracking.md`, TRK-DATA-002). The
     interaction adds these entries:

| Index | Type (serializer) | Default | Meaning |
|-------|-------------------|---------|---------|
| 8 | f32 (3) | 1.0 | width |
| 9 | f32 (3) | 1.0 | height |
| 10 | Boolean (8) | false | response |

  2. The entity box of the interaction (section 0.1) has the width of entry 8 and the height of
     entry 9 at each time. The size `0 × 0` of the type in `entity_types.json` does not apply to
     the entity box. Thus an interaction with no entry 8 or 9 has the entity box `1 × 1`.
  3. The client keeps a second size for each interaction: the point size. The points of the
     interaction (CENTS-RIDE-009) and its eye height use the point size, not the entity box.
  4. The client also keeps one flag for each interaction: the size flag. The add of the entity
     (CENTS-LIFE-001) sets the flag to false. A `minecraft:set_entity_data` for the entity that
     contains the entry 6, 8 or 9 sets the flag to true. An entry with a value equal to the
     current value also sets the flag. Only a new add of the entity id sets the flag to false
     again.
  5. While the size flag is false, the point size is `0 × 0`. While the size flag is true, the
     point size has the current width of entry 8 and the current height of entry 9. An entry that
     did not arrive keeps its default 1.0 (CENTS-DATA-007).
  6. The passenger point is `(0, h, 0)`, with `h` the height of the point size. The vehicle point
     is `(0, 0, 0)`. The eye height is 0 while the size flag is false. While the size flag is true,
     the eye height is the `binary32` product `0.85f · h`. An interaction is not a living entity,
     so no scale applies.
- **Postconditions:**
  - An interaction with no entry 6, 8 or 9 since its add carries its passenger at its own
    position. Its entity box is `1 × 1`.
  - A vanilla server does not send an entry with the value 1.0 (CENTS-DATA-007, item 2). Thus an
    interaction with the width 1.0 and the height 1.0 also carries its passenger at its own
    position.
  - An interaction with the entry `(9, 3.0)` alone has the point size `1 × 3`. It carries its
    passenger 3 blocks above its position.
  - An interaction with the entry `(8, 2.0)` alone has the point size `2 × 1`. It carries its
    passenger 1 block above its position.
  - A server that sends `(8, 1.0)` or `(9, 1.0)` for an interaction with no other size entry
    makes the point size `1 × 1`. The interaction then carries its passenger 1 block above its
    position.

Provenance: `source_suggested_black_box_confirmed` for item 1 (CENTS-E14 shows the entries 8 and
9) and for the passenger point with no entry and with an entry 9 alone (CENTS-E13 shows the seat on
an interaction with no size, with the height 2.0, and with the width 1.0 and the height 1.0);
`source_suggested` for item 2, for the eye height, for the entry 6, for an entry 8 alone and for an
entry with the value 1.0. Kind: wire for item 1; semantic for item 2; quirk for items 3 to 6
(CENTS-QRK-001). Confidence: high. Experiment for an entry 8 alone: summon an `interaction` with
the width 2.0 and no height, with an armor stand as its passenger, as CENTS-E13 does. The
passenger is 1.0 above the interaction on the server and on the vanilla client.

### CENTS-DATA-007: Defaults of the entries that change a box

- **Inputs:** a client entity that the client adds (CENTS-LIFE-001).
- **Behavior:**
  1. At the add, the client gives each entry of the table below its default. The default stays
     until a `minecraft:set_entity_data` sets the entry.
  2. A vanilla server does not send an entry that has the default value at the add (TRK-DATA-003).
     Thus an entity can keep a default for its full life on the client.
  3. The box and the points of CENTS-RIDE-009 to CENTS-RIDE-011 use the current values from the
     add. Before the first entry, they use the defaults. The points and the eye height of an
     interaction are the exception: they use the point size of CENTS-DATA-006, which is `0 × 0`
     until the first entry 6, 8 or 9.

| Types | Index | Type (serializer) | Default | Meaning |
|-------|-------|-------------------|---------|---------|
| `armor_stand` | 15 | byte (0) | 0 | flags (CENTS-DATA-005) |
| `interaction` | 8 and 9 | f32 (3) | 1.0 | width and height of the entity box (CENTS-DATA-006) |
| `phantom` | 16 | VarInt (1) | 0 | size |
| `slime`, `magma_cube`, `sulfur_cube` | 18 | VarInt (1) | 1 | size |
| `camel`, `camel_husk` | 20 | VarLong (2) | 0 | last pose tick |
| `shulker` | 16 | direction (12) | 0 (`down`) | attach face |
| `shulker` | 17 | byte (0) | 0 | raw peek |
| `pufferfish` | 17 | VarInt (1) | 0 | puff state |
| `salmon` | 17 | VarInt (1) | 1 (`medium`) | size type |
| `sniffer` | 18 | sniffer state (35) | 0 (`idling`) | state |
| `polar_bear` | 18 | Boolean (8) | false | standing |

- **Postconditions:** with no entry, these results apply from the add:
  - A pufferfish has the factor 0.5f. Its box is `0.35f × 0.35f`, and its passenger point is
    `(0, 0.35f, 0)`.
  - A phantom, a salmon, a cube mob and a shulker have the factor 1.
  - A camel stands (CENTS-RIDE-011, item 7). A sniffer is not in the digging state. An armor
    stand is not small and is not a marker.

Provenance: `source_suggested_black_box_confirmed`. Kind: wire for the table; semantic for the
postconditions. Confidence: high. CENTS-E14 shows that a vanilla server does not send these entries
for an entity with the default values. It shows the entry of a phantom, a slime and a salmon with
another value. CENTS-E13 shows
the seat on a pufferfish with the puff state 0 and on a shulker with the default entries.

---

## 12. Equipment

### CENTS-EQUIP-001: Equipment of an entity

- **Inputs:** the packet `minecraft:set_equipment`: an entity id and a list of entries. Each
  entry is a slot byte and an item stack. The bits 0 to 6 of the slot byte are the slot id. Bit
  7 is set when another entry follows.
- **Behavior:**
  1. The slot ids are:

| Id | Slot |
|----|------|
| 0 | `mainhand` |
| 1 | `offhand` |
| 2 | `feet` |
| 3 | `legs` |
| 4 | `chest` |
| 5 | `head` |
| 6 | `body` |
| 7 | `saddle` |

  2. For a living entity, the client stores the item stack of each entry in its slot. An empty
     item stack makes the slot empty. A slot that the packet does not contain keeps its stack.
  3. Each slot is empty when the client adds the entity. The client deletes the equipment with
     the entity (CENTS-LIFE-002).
  4. The equippable asset of a stack is the value `asset_id` of its `minecraft:equippable`
     component. The client takes the component from the component patch of the stack when the
     patch contains it. When the patch removes the component, the stack has no equippable
     asset. Otherwise, the client takes the default component of the item, from the item
     definitions (`assets/mcrs/item_definition/`).
  5. A stack with no `minecraft:equippable` component, or a component with no `asset_id`, has
     no equippable asset.
- **Postconditions:** the queries `equipment_asset` and `equipment_texture` of
  `molang-queries.md` read the equippable asset of a slot. The query `is_saddled` is 1 when the
  slot `saddle` is not empty.

Provenance: `source_suggested`. Kind: wire for 1; semantic for the others. Confidence: medium.
Experiment: put a saddle on a pig. Capture the packet `minecraft:set_equipment`. The slot byte
is 7. The asset is `minecraft:saddle`. Remove the saddle with shears. The next packet has an
empty stack for the slot 7.

---

## 13. Flags from the world

### CENTS-FLAG-001: On ground

- **Inputs:** the on-ground flag of a move packet, a position sync or a teleport.
- **Behavior:**
  1. The on-ground flag becomes the value of the last packet. It is false when the client adds
     the entity.
  2. For a simulated entity, the move of the client step (CENTS-SIM-002) also sets the flag, as
     `entity-physics.md`, PHY-FLG-001 and PHY-FLG-002, state. A move with a displacement of zero
     length does not change the flag. Thus the flag of a packet stays until a later move of the
     client step changes it.
- **Postconditions:** the query `is_on_ground` is the on-ground flag.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: push a frog
from a block. The flag changes when the frog lands.

### CENTS-FLAG-002: In water

- **Inputs:** the type, the position and the current box of the entity; the fluids of the client
  world.
- **Behavior:** the client computes the in-water flag from its own world. The flag is true when the
  entity is in water (`entity-fluids.md`, FLD-DET-002). `entity-fluids.md`, FLD-DET-004, states the
  moment of the test in the tick and the types with no test. The client uses the same rows as the
  server, with these points:
  1. For an entity with the path of CENTS-INTERP-001, the test uses the position after the step of
     the interpolation (CENTS-TICK-001, step 2).
  2. A falling block and each other type with no fluid test have the flag false in each tick.
  3. An experience orb has no test in its first tick (CENTS-SIM-002, item 4).
  4. The box is the current entity box (section 0.1), with the size of a slime and the scale. It is
     not the box of the frame.
- **Postconditions:**
  - The query `is_in_water` is the in-water flag. The server does not send this flag.
  - The flag is false before the first test. It keeps its value while the entity does not tick
    (CENTS-TIME-004).

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: CENTS-E17.

---

## 14. Values of one frame

### CENTS-FRAME-001: Values that the renderer and the queries read

- **Inputs:** the current values and the previous values of the entity; `pt`.
- **Behavior:** in each frame, the client computes these values one time:

| Value | Formula | Query |
|-------|---------|-------|
| position | `lerp(pt, previous position, position)` | — |
| body yaw | `wrap(alerp(pt, previous body yaw, body yaw))` | `body_y_rotation` |
| head yaw | `wrap(alerp(pt, previous head yaw, head yaw))` | `head_y_rotation` |
| relative head yaw | `wrap(head yaw − body yaw)`, with the frame values | `target_y_rotation` |
| pitch | `lerp(pt, previous pitch, pitch)` | `target_x_rotation`, `head_x_rotation` |
| entity clock | `C = age + pt`, in ticks | `life_time` (`C / 20`), `delta_time` |
| walk position and speed | CENTS-WALK-002 | `modified_distance_moved`, `modified_move_speed` |
| death time | CENTS-DEATH-002 | `death_ticks` |
| hurt time | the current hurt time | `hurt_time` |
| partial tick | `pt` | `frame_alpha` |
| eye position | the frame position plus `(0, eye height, 0)` | — |
| in-water flag | the flag of the last tick (CENTS-FLAG-002) | `is_in_water` |
| upside down | the custom name of index 2 (`client-entity-render.md`, CEREN-PLACE-005) | — (it negates the relative head yaw and the pitch) |
| vehicle and riders | the passenger links (CENTS-RIDE-002) at the end of the last tick | `is_riding`, `has_rider` |

  The eye height is the term of section 0.1. The renderer and the queries read these values
  from one record of the frame.
- **Postconditions:** each query reads the same value in all expressions of one frame.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: record a pig at
240 Hz while it turns. The body and the head turn in each frame, not only in each tick.

### CENTS-FRAME-002: Ground speed and movement

- **Inputs:** the movement `(dx, dy, dz)` of step 2 of CENTS-TICK-001.
- **Behavior:**
  1. The ground speed is `sqrt(dx² + dz²) · 20`, in blocks per second.
  2. The vertical speed is `dy · 20`, in blocks per second.
  3. The entity is moving when the position after the latest tick differs from the position
     after the tick before it by more than `1e-5` block on at least one axis.
- **Postconditions:** the queries `ground_speed`, `vertical_speed` and `is_moving` read these
  values.

Provenance: `source_suggested`. Kind: semantic. Confidence: low. Experiment: lead a pig at a
known speed. Compare the ground speed with the distance per second.

---

## 15. Velocity

### CENTS-VEL-001: Packets that set the velocity

- **Inputs:** `minecraft:add_entity`; `minecraft:set_entity_motion` with an entity id and a
  velocity; `minecraft:add_entity_motion` with an entity id and an impulse;
  `minecraft:teleport_entity`. The velocity and the impulse of each packet are the decoded
  value, in blocks for each tick.
- **Behavior:**
  1. `minecraft:add_entity` sets the velocity (CENTS-LIFE-001, item 10).
  2. When the entity id of `minecraft:set_entity_motion` or `minecraft:add_entity_motion` has
     no client entity, the client ignores the packet.
  3. When the id is the id of the local player, `entity-physics.md`, PHY-SRV-009, applies.
  4. When the id is the id of another player, CENTS-VEL-003 applies.
  5. For each other client entity, the velocity becomes the velocity of the packet at once. The
     packet does not change the position, the rotation, the path or the interpolation.
  6. A `minecraft:add_entity_motion` packet acts as a `minecraft:set_entity_motion` packet whose
     velocity is the sum of the current velocity of the entity and the impulse. The steps 3 to
     5 use that sum.
  7. `minecraft:teleport_entity` sets the velocity (CENTS-MOVE-004, item 4).
  8. No other packet of this document changes the velocity.
- **Postconditions:** the next step of a simulated entity (CENTS-SIM-002) starts from the new
  velocity. The velocity of a living entity does not move it (section 4). A user of the library
  reads the velocity of each non-local entity after each packet and each tick.

Provenance: `source_suggested`; item 5 `source_suggested_black_box_confirmed` for an item by
CENTS-E3 (section 21). Kind: semantic. Confidence: high.

### CENTS-VEL-002: Decay of the velocity of a living entity

- **Inputs:** a non-local living entity that is not a player, in a tick of the entity; the
  interpolation state after step 2 of CENTS-TICK-001.
- **Behavior:**
  1. When the interpolation is active (`T` > 0), the velocity does not change in this tick.
  2. Otherwise, the velocity becomes `v × 0.98`, in `f64`, on each axis.
  3. Then each axis of the velocity with an absolute value less than `0.003` becomes 0. The
     test is separate for X, for Y and for Z.
- **Postconditions:** the velocity never changes the position of the entity. After a
  `set_entity_motion` while no interpolation is active, the velocity goes to zero: a value of
  1 block for each tick becomes 0 after 288 ticks. Another player does not use this
  rule.

| Constant | Value |
|----------|-------|
| decay factor | `0.98` (`f64`) |
| cutoff of one axis | `0.003` (strict: a value equal to the cutoff stays) |

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: CENTS-E5
(section 21).

### CENTS-VEL-003: Velocity of another player

- **Inputs:** `minecraft:set_entity_motion` for a player that is not the local player; the
  velocity `u` of the packet.
- **Behavior:**
  1. The packet sets a target velocity `u` and a count `k` = 3. It does not change the velocity.
  2. In each tick of the player while `k` > 0, the velocity `v` becomes `v + (u − v) / k`, in
     `f64`, and `k` decreases by 1.
  3. The velocity of another player has no decay and no cutoff.
- **Postconditions:** with no other packet, the velocity is `u` after 3 ticks. A teleport sets
  the velocity at once (CENTS-MOVE-004). The count that remains then continues to the target `u`.

Provenance: `source_suggested`. Kind: semantic. Confidence: low. Experiment: CENTS-E7
(section 21).

---

## 16. Simulated entities

The client moves a simulated entity with the step that the server uses for its type. Thus the
client shows a smooth movement between two updates of the server. The server sends an update
each 20 ticks for an item, a falling block and an orb, and each 10 ticks for a primed TNT
(`entity-physics.md`, PHY-CMP-001). The server keeps the authority. A user of the library reads
the predicted position after each tick.

### CENTS-SIM-001: Tick of a simulated entity

- **Inputs:** a simulated entity that ticks (CENTS-TIME-004).
- **Behavior:** in each tick, the client does these steps in this order:
  1. The previous position, yaw and pitch become the current values.
  2. For an orb only, the client does one step of the orb interpolation (CENTS-SIM-004).
  3. The age increases by 1 (CENTS-TIME-002).
  4. The client does the step of the type (CENTS-SIM-002).
- **Postconditions:** a simulated entity has no path, no head yaw, no body yaw, no walk
  accumulator, no hurt time and no death time. CENTS-INTERP-001 to CENTS-INTERP-004 and
  CENTS-TICK-001 do not apply to it. The frame position is the position of CENTS-FRAME-001.

Provenance: `source_suggested_black_box_confirmed` by CENTS-E1 (section 21). Kind: semantic.
Confidence: high.

### CENTS-SIM-002: Step of the type

- **Inputs:** a simulated entity in step 4 of CENTS-SIM-001; its position, its velocity and its
  on-ground flag on the client; the blocks and the fluids of the client world (CENTS-SIM-005).
- **Behavior:** the client does the step of the server for the type, from the client values.
  The table gives the differences. "Remove" means that the client removes the client entity as
  CENTS-LIFE-002 does, with no packet.

| Type | Steps that the client does | Steps of the server that the client does not do |
|------|---------------------------|-------------------------------------------------|
| item | `item-entity.md`, IEN-MOV-006: step 2 (remove the item when its stack is empty), the fluid test and the fluid update of step 3, the removal below the world of step 4 (IEN-MOV-004), the move of step 6 with the row "item" of `entity-physics.md`, PHY-ORD-005, and the fluid test of step 9 | the portal, the burn, the pickup delay, the push out of a solid block, the merge, the removal at the age 6000, the pickup, the damage of the block effects |
| falling block | `falling-block.md`, FBK-TCK-001: step 1 (remove the falling block when its state is `air`), the gravity, the move and the block effects of step 3, and the drag `0.98F` of step 7 | the ground rule of the row "falling block" of PHY-ORD-005, the target cell, the landing, the drop, the time limits |
| primed TNT | the row "primed TNT" of PHY-ORD-005, the ground rule included; then the fuse of `explosions.md`, EXP-TNT-001: the fuse decreases by 1, and when it is 0 or less the client removes the TNT; otherwise the fluid test | the explosion |
| experience orb | `experience.md`, XP-ORB-001, steps 1 to 3 and the move of steps 8 to 10 with the row "experience orb" of PHY-ORD-005; the removal below the world of the base tick of step 1 | step 4 (the lava step, XP-ORB-003) and step 6 (the attraction, XP-ATT-001, XP-ATT-002), which are out of scope (section 0.4); step 5 (the merge), step 7 (the push), the removal at the age 6000 of step 11 (CENTS-DEV-002), the pickup |

  Additional rules:
  1. The block effects of a move change only the movement on the client, for example the slow
     movement in a cobweb. An effect that damages the entity or changes the world is on the
     server only.
  2. The block state of a falling block is the block state with the numeric id of the data
     value of `minecraft:add_entity`. A data value with no block state gives `air`. Thus the
     client removes such a falling block in its first tick.
  3. The stack of an item and the fuse of a TNT are the values of the entity data
     (CENTS-DATA-001). A later `minecraft:set_entity_data` replaces the fuse that the client
     counts.
     The entry "no gravity" of the entity data (`entity-tracking.md`, index 5) is the
     no-gravity value of the step: while it is true, the step applies no gravity.
  4. In its first tick after the add, an orb does not do the step of its type. Steps 1 to 3 of
     CENTS-SIM-001 occur.
  5. For an orb, the client does the move of the row "experience orb" of PHY-ORD-005, the skip
     of the first tick (item 4) and the interpolation of CENTS-SIM-004. It does not do the lava step (XP-ORB-003) or the
     attraction (XP-ATT-001, XP-ATT-002), because this document does not state them. Against a
     vanilla server, an orb in lava or near a player thus departs from the server position. The
     next update of the server corrects the position through CENTS-SIM-004.
  6. A falling block that lands on the client stays, with drag only, until
     `minecraft:remove_entities` arrives. The removal below the world does not apply to a
     falling block or to a TNT.
  7. The phase of the rest cycle of an item (PHY-ORD-005, "Item, rest") is unspecified on the
     client. The stop of `entity-physics.md`, PHY-DEV-014, is unspecified on the client. Both
     change the position of an item at rest by less than `1e-5` block in a tick.
- **Postconditions:** between two updates, the client position of an entity that moves through
  air is equal to the server position. An orb that the server attracts to a player is an
  exception (item 5). Only the server removes an item or an orb at the age 6000, an orb that a
  player takes, and a falling block that lands.

Provenance: `source_suggested`; the move through air of the four types, item 4 and the removal of
the TNT `source_suggested_black_box_confirmed` by CENTS-E1, the removal below the world by
CENTS-E4 (section 21). Kind: semantic. Confidence: medium.

### CENTS-SIM-003: Position update of an item, a falling block and a primed TNT

- **Inputs:** an item, a falling block or a primed TNT; a relative move (CENTS-MOVE-002), a
  position sync that does not snap (CENTS-MOVE-003, item 4) or a teleport that does not snap
  (CENTS-MOVE-004, item 3).
- **Behavior:**
  1. The position becomes the end position of the path, or the new position of the teleport.
     The client uses only the end position of a stepped path.
  2. When the packet has a rotation, the yaw becomes `rem` of the yaw of the packet, and the pitch
     becomes its limited pitch (CENTS-ROT-001).
  3. The previous position, yaw and pitch do not change.
  4. The client starts no interpolation.
- **Postconditions:** the next tick steps from the new position. A frame before that tick
  interpolates from the old previous position to the new position.

Provenance: `source_suggested_black_box_confirmed` by CENTS-E1, CENTS-E2 and CENTS-E3 (section
21). Kind: semantic. Confidence: high.

### CENTS-SIM-004: Interpolation of an orb

- **Inputs:** an experience orb; its target point `Z` (a position, a yaw and a pitch); its count
  `r` of interpolation steps, an integer that is 0 after the add; its last point `A`. The
  interpolation is active while `r` > 0.
- **Behavior:**
  1. A start occurs for a relative move (CENTS-MOVE-002), a position sync that does not snap
     (CENTS-MOVE-003, item 4) and a teleport that does not snap (CENTS-MOVE-004, item 3).
  2. At a start, the reference point is `Z` when the interpolation is active. Otherwise, it is
     the current position, yaw and pitch. A missing path gives the position of the reference
     point. A missing rotation gives the yaw and the pitch of the reference point.
  3. When the interpolation is active and `Z` is equal to the new position, yaw and pitch, the
     start changes nothing.
  4. Otherwise, `Z` becomes the new position, yaw and pitch, `r` becomes 3, and `A` becomes the
     current position, yaw and pitch.
  5. In step 2 of each tick (CENTS-SIM-001) while `r` > 0:
     1. `Z` moves by the change of the position and the rotation since `A`, as
        CENTS-INTERP-004 states for `Z`. The point `A` and the path of that rule do not apply.
     2. Let `a = 1 / r`, in `f64`. The position becomes `lerp(a, position, position of Z)`. The
        yaw becomes `alerp(a, yaw, yaw of Z)`. The pitch becomes `lerp(a, pitch, pitch of Z)`.
        The client widens the two `f32` angles to `f64` and computes the yaw and the pitch in
        `f64`, with `a` in `f64`. It then narrows each result to `f32`. The yaw becomes the
        narrowed yaw `% 360`. The pitch becomes the narrowed pitch `% 360`, clamped to
        `[−90, 90]`. The operator `%` is the `f32` remainder, with the sign of the dividend. These
        are the limits of CENTS-ROT-001. `Z` has no limit.
     3. `r` decreases by 1. `A` becomes the current position, yaw and pitch.
  6. A snap (CENTS-MOVE-003, CENTS-MOVE-004) does not change `r`, `Z` or `A`. Thus, while
     `r` > 0, item 5.1 of the next step moves `Z` by the change since `A`. That change includes
     the distance and the rotation of the snap.
- **Postconditions:** with no velocity, an orb reaches `Z` at the end of the third tick, at
  `1/3`, `2/3` and all of the distance. The step of the type also moves the orb in each tick,
  and item 5.1 moves `Z` by that movement. A start with no change of position, for example the
  first relative move after the add, gives an interpolation of 3 ticks that does not move the
  orb.

| Constant | Value |
|----------|-------|
| interpolation steps | 3 |
| threshold of item 5.1 | `|Δ|²` > `1e-5` (CENTS-INTERP-004) |

Provenance: `source_suggested_black_box_confirmed` by CENTS-E1 and CENTS-E2 (section 21); the
types of item 5.2 and the point `A` of item 6 `source_suggested`. Kind: semantic. Confidence:
high.

### CENTS-SIM-005: Absent chunk data

- **Inputs:** a simulated entity; the loaded chunks of the client.
- **Behavior:**
  1. When the chunk that contains the position of the entity is not loaded, the entity does not
     tick (CENTS-TIME-004). Its position, velocity and age do not change. The packets of sections 3
     and 15 still apply. A position sync snaps (CENTS-MOVE-003, item 3).
  2. When the entity ticks, the step reads each block of a chunk that is not loaded as `air`:
     no collision shape, no fluid, and the friction `0.6`.
- **Postconditions:** an entity near the edge of the loaded chunks can move into a place where
  the server has a block. The next update of the server corrects the position.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: CENTS-E6
(section 21).

---

## 17. Passengers

This section states how the client keeps the passenger lists that the server sends, and what
the client does when a passenger list changes. It does not state the volume of a riding sound,
the control of a vehicle or the camera of a passenger (`client-camera.md`).

### CENTS-RIDE-001: Wire form of `minecraft:set_passengers`

- **Inputs:** the packet `minecraft:set_passengers`.
- **Behavior:**
  1. The first field is the entity id of the vehicle, as a `VarInt`.
  2. The second field is the list of passenger ids: a `VarInt` count, then each entity id as a
     `VarInt`.
  3. A count that is negative, or more than the number of bytes that remain after the count, is
     a decode error.
  4. The list states all passengers of the vehicle, in the order of the passenger list on the
     server. An empty list states that the vehicle has no passenger.
- **Postconditions:** one packet states the whole passenger list of one vehicle. It does not
  state the passengers of a passenger.

Provenance: `source_suggested`. Kind: wire. Confidence: high. Experiment: CENTS-E9 (section 21).

### CENTS-RIDE-002: Apply a passenger list

- **Inputs:** `minecraft:set_passengers` with the vehicle id `V` and the list `L`; the client
  entities.
- **Behavior:**
  1. When `V` has no client entity, the client ignores the packet. No vehicle and no passenger
     list changes.
  2. Each passenger of the vehicle `V` leaves it. The passengers of such a passenger stay on it.
     The passenger list of `V` is then empty.
  3. The client then reads the ids of `L` in their order. It skips an id in each of these cases:
     - the id has no client entity;
     - the entity is already a passenger of `V`, because the id occurs two times in `L`;
     - the entity is `V`, or the entity carries `V`;
     - `V` has the type `minecraft:marker` or `minecraft:ominous_item_spawner`. These types carry
       no passenger.
  4. For each id that the client does not skip, the client does these steps:
     1. When the entity has another vehicle, it leaves that vehicle. The order of the other
        passengers of that vehicle does not change.
     2. The entity becomes a passenger of `V`, at the end of the passenger list of `V`.
     3. The pose of the entity (CENTS-DATA-002, index 6) becomes `standing`.
     4. CENTS-RIDE-003 and CENTS-RIDE-004 apply when their conditions are true.
  5. The client does not change the position or the velocity of an entity that leaves a vehicle
     or that becomes a passenger.
- **Postconditions:**
  - The passenger list of `V` is `L` without the skipped ids, in the order of `L`.
  - A passenger of `V` that is not in `L` has no vehicle after the packet.
  - Each client entity has zero or one vehicle. No client entity carries itself.
  - A user of the library reads the vehicle and the passenger list of each client entity after
    each packet.

Provenance: `source_suggested`. Kind: semantic. Confidence: high. Experiment: CENTS-E9 (section 21).

### CENTS-RIDE-003: Rotation of a new passenger of a horse type

- **Inputs:** an entity that CENTS-RIDE-002, item 4, adds to a vehicle `V` of one of these types:
  `minecraft:horse`, `minecraft:donkey`, `minecraft:mule`, `minecraft:llama`,
  `minecraft:trader_llama`, `minecraft:skeleton_horse`, `minecraft:zombie_horse`,
  `minecraft:camel` and `minecraft:camel_husk`; the previous head yaw `h` and the previous pitch
  `p` of `V`.
- **Behavior:**
  1. When the entity was a passenger of `V` before the packet, its rotation does not change
     (CENTS-DEV-003).
  2. Otherwise, the yaw of the entity becomes `h % 360`. The pitch becomes
     `clamp(p, −90, 90) % 360`. The operator `%` is the `f32` remainder, with the sign of the
     dividend.
  3. The previous yaw and the previous pitch of the entity become the new yaw and pitch.
  4. The head yaw and the body yaw of the entity do not change.
- **Postconditions:** when the entity is the local player, the camera faces the direction of `V`
  in the next frame, with no turn over several frames.

Provenance: `source_suggested`; `design` for item 1. Kind: semantic; deviation for item 1.
Confidence: medium. Experiment: CENTS-E10 (section 21).

### CENTS-RIDE-004: The local player becomes a passenger

- **Inputs:** CENTS-RIDE-002, item 4, adds the local player to the vehicle `V`; the passenger
  lists before the packet.
- **Behavior:**
  1. The ride is new when `V` did not carry the local player before the packet.
  2. When the ride is new and `V` is a boat or a raft, the yaw, the previous yaw and the head yaw
     of the local player become the yaw of `V`. The pitch does not change. The boats and the
     rafts are the types of the entity type tag `minecraft:boat`, each `<wood>_chest_boat` type
     and `minecraft:bamboo_chest_raft`.
  3. When the ride is new, the overlay message (`client-chat.md`, CHAT-RECV-005) becomes the
     text of the translation key `mount.onboard`. Its one argument is the name of the key that
     `key.sneak` binds. For a vehicle of the type `minecraft:cushion`, the translation key is
     `mount.sit`. When the narrator is on, it says the text at once.
  4. The riding sound that plays stops. Then the client starts the riding sound of the type of
     `V` from the table below, also when the ride is not new. A type that is not in the table
     has no riding sound. A riding sound stops when the local player does not ride `V`, or when
     the client removes `V`.
  5. The client forgets the remembered vehicle id (CENTS-RIDE-005).

| Type of `V` | Riding sound |
|-------------|--------------|
| `minecraft:minecart`, `minecraft:chest_minecart`, `minecraft:furnace_minecart`, `minecraft:hopper_minecart`, `minecraft:tnt_minecart`, `minecraft:spawner_minecart`, `minecraft:command_block_minecart` | two sounds: `minecraft:entity.minecart.inside`, which is silent while the local player is under water, and `minecraft:entity.minecart.inside.underwater`, which is silent while the local player is not under water |
| `minecraft:happy_ghast` | `minecraft:entity.happy_ghast.riding` |
| `minecraft:nautilus` | `minecraft:entity.nautilus.riding` |
| `minecraft:zombie_nautilus` | `minecraft:entity.zombie_nautilus.riding` |

- **Postconditions:** a passenger list that the server sends again with the local player does not
  show the message again. The message and the alignment to a boat occur one time for each ride.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: CENTS-E10 (section
21).

### CENTS-RIDE-005: Removal of a vehicle or a passenger

- **Inputs:** CENTS-LIFE-002 removes the client entity `E`; `minecraft:teleport_entity` with an id
  that has no client entity.
- **Behavior:**
  1. When `E` is a passenger, it leaves its vehicle. The order of the other passengers of that
     vehicle does not change.
  2. Each passenger of `E` leaves `E`. It keeps its position. Its own passengers stay on it.
  3. When `E` carries the local player before the removal, the client remembers the id of `E`.
     "Carries" has the meaning of section 0.1: the local player is a passenger of `E` at any
     depth. Thus the removal of a boat remembers the id of the boat also when the local player
     rides a pig in the boat. This id is the remembered vehicle id. A new remembered vehicle id
     replaces the old one.
  4. The client forgets the remembered vehicle id when `minecraft:add_entity` adds an entity with
     that id, and in CENTS-RIDE-004, item 5.
  5. When `minecraft:teleport_entity` has the remembered vehicle id, the client applies the
     teleport to the local player:
     1. The client computes the absolute position, velocity, yaw and pitch as CENTS-MOVE-004,
        item 1, states. The current values are those of the local player.
     2. The client sets these values at once, as CENTS-MOVE-004, item 2, states for `D²` > 4096.
        This occurs at each distance. The client starts no interpolation.
     3. The on-ground flag of the local player does not change. The client sends no packet.
  6. The client ignores `minecraft:teleport_entity` for each other id that has no client entity.
- **Postconditions:** an entity that leaves a vehicle because of a removal ticks as an entity
  that is not a passenger from the next tick (CENTS-TIME-004). When the server moves
  the removed vehicle of the local player with a teleport, the local player moves to that place.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: CENTS-E11
(section 21).

### CENTS-RIDE-006: Order with other entity packets

- **Inputs:** the packets of section 2, section 3 and `minecraft:set_passengers`, in their arrival
  order.
- **Behavior:**
  1. The client applies `minecraft:set_passengers` at its place in the arrival order
     (CENTS-TIME-001). A packet before it sees the old passenger lists. A packet after it sees the
     new passenger lists.
  2. The client does not keep a skipped id for a later packet. A later `minecraft:add_entity` with
     that id does not make the entity a passenger.
  3. A vanilla server sends `minecraft:set_passengers` after `minecraft:add_entity` in two cases.
     When the added entity carries a passenger, the packet states the passenger list of the added
     entity. When the added entity is a passenger, the packet states the passenger list of its
     vehicle.
  4. When a passenger list changes on the server, the server sends one `minecraft:set_passengers`
     with the whole new list in its next entity update.
  5. A position packet for a passenger applies as sections 3 and 4 state. The next tick of the
     passenger sets its position again (CENTS-RIDE-007, item 5).
- **Postconditions:** with item 3, the client forms each relation when the second of the two
  entities arrives, in each order of the two `minecraft:add_entity` packets.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: CENTS-E9 (section
21).

### CENTS-RIDE-007: Tick of a passenger

- **Inputs:** a client tick; a client entity that is not a passenger and that ticks
  (CENTS-TIME-004); the entities that it carries.
- **Behavior:**
  1. A passenger does not tick by itself. It ticks in the tick of its vehicle, after the vehicle.
  2. After an entity ticks, each passenger of its passenger list ticks, in the order of the list.
     After each passenger, the passengers of that passenger tick in the same way.
  3. A passenger that is not a player ticks only when the chunk that contains its position is
     loaded. When a passenger does not tick, its own passengers do not tick in that tick.
  4. The passenger does the tick of its kind: CENTS-TICK-001, CENTS-SIM-001, or the tick of the
     local player (`entity-physics.md`). The velocity of the passenger becomes `(0, 0, 0)` after step 2 of
     CENTS-TICK-001 or CENTS-SIM-001, and before the tick of the local player.
  5. At the end of its tick, the position of the passenger becomes its seat position
     (`teleport-confirmation.md`, section 0.1). CENTS-RIDE-008 gives the seat position. The
     vehicle gives it from its own position after its tick in this client tick. The previous
     position of the passenger does not change.
  6. Items 4 and 5 apply also to the local player. The local player does its own tick, and then
     its vehicle sets its seat position. Thus the local player is at its seat position at the end
     of its own tick. This occurs also when the chunk of the local player is not loaded (item 3).
     When the vehicle does not tick, the local player does not tick (CENTS-TIME-005, item 5).
- **Postconditions:** a frame shows the passenger between its previous position and its seat
  position (CENTS-FRAME-001). An entity move of a passenger does not change its position after
  the next tick of its vehicle. The position that the local player has after its tick is the seat
  position, also when its own movement in the tick moved it.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: CENTS-E9 (section
21).

### CENTS-RIDE-008: Seat position

- **Inputs:** a vehicle `V` with the position `p` and the yaw `y_V` after its tick; its passenger
  `E` with the index `i` in the passenger list of `V`; the count `n` of the passengers of `V`.
- **Behavior:**
  1. The client selects the passenger point list of `V` (CENTS-RIDE-009, CENTS-RIDE-010). The
     point is the entry with the index `clamp(i, 0, m − 1)`, with `m` the length of the list.
     A vehicle with its own rule (CENTS-RIDE-011) gives its point from that rule.
  2. The client turns the point by `y_V` (item 5).
  3. The client selects the first vehicle point of `E` (CENTS-RIDE-009, CENTS-RIDE-010).
     CENTS-RIDE-011 can replace it. Each vehicle point has `x = 0` and `z = 0`, so a turn does not
     change it.
  4. The seat position is `p + turned passenger point − vehicle point of E`. Each coordinate is an
     `f64` sum.
  5. The turn by a yaw `y` in degrees: let `a = f32(−y · f32(π / 180))`. Let `c = cosT(a)` and
     `s = sinT(a)`, with the sine table of `numeric.md`, NUM-TRIG-003. A point `(x, h, z)` becomes
     `(x · c + z · s, h, z · c − x · s)`, in `f64`.
- **Postconditions:**
  - In the frame of the vehicle, the local axis +Z points in the facing direction of `V`
    (section 0.1, "Yaw"). The local axis +X points to the left side of `V`. The local axis +Y
    points up.
  - At yaw 0, the local axes are the world axes. At yaw 90, the local +Z is the world −X, and the
    local +X is the world +Z.
  - Example: a chicken at yaw 90 has the point `(0, 0.7, −0.1)`. Its passenger is 0.1 block to
    +X of the chicken.
  - Example: a minecart carries a mannequin in the standing pose. The seat is
    `p + (0, 0.1875f, 0) − (0, 0.6, 0)`. The mannequin is 0.4125 block below the minecart.
  - The seat position does not depend on the yaw of `E`.

Provenance: `source_suggested_black_box_confirmed`. Kind: semantic. Confidence: high. Experiment
CENTS-E12 (section 21) confirms the turn at yaw 30 and yaw 90, and the subtraction of the
vehicle point of a zombie and of a mannequin.

### CENTS-RIDE-009: Points of a type

- **Inputs:** the type of an entity; its pose; its baby flag; its scale `s` (section 0.1); its
  entity data.
- **Behavior:**
  1. Each entity has a list of passenger points and a list of vehicle points. Each point is an
     `f64` triple. The points belong to the box of the entity: a factor that scales the box also
     scales the points (item 5).
  2. The default passenger point list has one point `(0, h, 0)`, with `h` the height of the box
     before each scale of item 5. The default vehicle point list has one point `(0, 0, 0)`.
  3. An adult has the points of the type from the two tables below. A type that the first table
     does not list has the default passenger point list. A type that the second table does not
     list has the default vehicle point list.
  4. A baby has the points of CENTS-RIDE-010. A baby is an entity with its baby flag set
     (CENTS-DATA-004). The baby flag of an armor stand is its small flag (CENTS-DATA-005).
  5. The box and the points of a living entity form in this order:
     1. The base (CENTS-RIDE-012, item 1): the adult box of the type, the baby box of
        CENTS-RIDE-010, or the box of the pose or the state.
     2. The factor of the state, from the third table below.
     3. The factor `s`.
  6. A scale multiplies the `x` and `z` of each point by the width factor, and `y` by the height
     factor. Each product is an `f64` product with the widened `f32` factor. A factor of exactly 1
     does not change the points. A fixed box does not scale: its points stay.
  7. An entity in the pose `sleeping` has the passenger point `(0, 0.2f, 0)` and the vehicle point
     `(0, 0, 0)`. Its box is fixed (CENTS-RIDE-012).
  8. An entity that is not a living entity has the box and the points of its type. The
     `minecraft:interaction` has the box and the points of CENTS-DATA-006.
  9. A `player` and a `mannequin` have the box of their pose from `entity-physics.md`,
     PHY-BOX-004, as the base of item 5. The passenger point is `(0, h, 0)`, with `h` the height of
     that box. The second table below gives the vehicle point. Before the factor `s`, the passenger
     point is:
     - `(0, 1.8f, 0)` in the pose `standing` and in each pose that PHY-BOX-004 gives as "other
       poses";
     - `(0, 1.5f, 0)` in the pose `crouching`;
     - `(0, 0.6f, 0)` in the poses `swimming`, `fall_flying` and `spin_attack`;
     - `(0, 0.2f, 0)` in the poses `sleeping` and `dying`. These two boxes are fixed, so `s` does
       not change the point.
- **Notation:** a number with the suffix `f` is the `binary32` value nearest to the decimal,
  widened to `f64`. A number without the suffix is the `f64` value nearest to the decimal. A
  triple with only `y` given is `(0, y, 0)`.

Passenger points of an adult:

| Types | Passenger points |
|-------|------------------|
| `cat` | `0.5125f` |
| `chicken` | `(0, 0.7, −0.1)` |
| `cow`, `mooshroom` | `1.36875f` |
| `donkey` | `1.1125f` |
| `drowned`, `frostbite`, `piglin`, `piglin_brute`, `zombie` | `2.0125f` |
| `elder_guardian` | `2.350625f` |
| `enderman` | `2.80625f` |
| `endermite`, `silverfish` | `0.2375f` |
| `ender_dragon` | `3.0f` |
| `evoker`, `illusioner`, `pillager`, `vindicator`, `zombified_piglin` | `2.0f` |
| `fox` | `(0, 0.6375, −0.25)` |
| `frog` | `(0, 0.375, −0.25)` |
| `ghast` | `4.0625f` |
| `happy_ghast` | four points, by index: `(0, 4.0, 1.7)`, `(−1.7, 4.0, 0)`, `(0, 4.0, −1.7)`, `(1.7, 4.0, 0)` |
| `goat` | `1.1125f` |
| `guardian` | `0.975f` |
| `hoglin`, `zoglin` | `1.49375f` |
| `horse` | `1.44375f` |
| `husk` | `2.075f` |
| `llama`, `trader_llama` | `(0, 1.37, −0.3)` |
| `minecart`, `chest_minecart`, `furnace_minecart`, `hopper_minecart`, `tnt_minecart`, `spawner_minecart`, `command_block_minecart` | `0.1875f` (CENTS-RIDE-011) |
| `mule` | `1.2125f` |
| `nautilus`, `zombie_nautilus` | `1.1375f` |
| `ocelot` | `0.6375f` |
| `parrot` | `0.4625f` |
| `phantom` | `0.3375f` |
| `pig` | `0.86875f` |
| `ravager` | `(0, 2.2625, −0.0625)` |
| `sheep` | `1.2375f` |
| `skeleton_horse`, `zombie_horse` | `1.31875f` |
| `sniffer` | `2.09375f` |
| `spider` | `0.765f` |
| `turtle` | `(0, 0.55625, −0.25)` |
| `vex` | `0.7375f` |
| `warden` | `3.15f` |
| `witch` | `2.2625f` |
| `wolf` | `(0, 0.81875, −0.0625)` |
| `zombie_villager` | `2.125f` |

For example, `strider` has the default `(0, 1.7f, 0)`, and `cushion` has `(0, 0.25f, 0)`. The
boats, the rafts, the camels and the cube mobs have their own rule (CENTS-RIDE-011).

Vehicle points of an adult:

| Types | Vehicle point |
|-------|---------------|
| `allay`, `vex` | `(0, −0.04f, 0)` |
| `ghast`, `happy_ghast` | `(0, −0.5f, 0)` |
| `phantom` | `0.125f` |
| `giant` | `3.75f` |
| `wither_skeleton` | `0.875f` |
| `bogged`, `skeleton`, `stray`, `parched`, `drowned`, `frostbite`, `husk`, `piglin`, `piglin_brute`, `zombie`, `zombie_villager`, `zombified_piglin` | `0.7f` |
| `evoker`, `illusioner`, `pillager`, `vindicator` | `0.6f` |
| `player`, `mannequin` | `0.6` in each pose except `fall_flying`, `swimming`, `spin_attack`, `sleeping` and `dying`; `(0, 0, 0)` in these five poses |

Factors of the state (item 5, step 2). The entity data indices are those of
`entity_types.json`:

| Type | Condition | Factor |
|------|-----------|--------|
| `goat` | the pose `long_jumping` | 0.7f on width and height |
| `phantom` | the size `n` (index 16) | `f32(1 + 0.15f · n)` on width and height |
| `pufferfish` | the puff state (index 17) | 0.5f for 0, 0.7f for 1, 1 for each other value |
| `salmon` | the size type (index 17) | 0.5f for 0 and each negative value; 1 for 1; 1.5f for 2 and each value more than 2 |
| `slime`, `magma_cube`, `sulfur_cube` | the size `n` (index 18) | `n` on width and height |
| `shulker` | the attach face (index 16) is down | `f32(1 + q)` on the height, with `q` the peek amount below |
| `polar_bear` | the stand counter `t` below, when `t` is more than 0 | `1.0f + t / 6.0f` on the height, in `f32` |

Points of a living entity with a base of CENTS-RIDE-012:

- `sniffer` in the digging state (index 18 has the value 5): the default points of that base.
- `warden` in the pose `digging` or `emerging`: the passenger point is `(0, 1, 0)`. The factor `s`
  does not apply.
- `armor_stand` with the marker flag (index 15, bit `0x10`): the passenger point is `(0, 0, 0)`. The
  marker flag has priority over the small flag (CENTS-DATA-005).

The peek amount `q` of a shulker is 0 when the client adds the entity. In each tick of the
shulker, `q` moves toward `r · 0.01f` by at most 0.05f, with `r` the raw peek (index 17). The box
of that tick uses the value of `q` after the move.

The size type of a salmon is a `VarInt`, so an entry can carry each `i32` value. A vanilla server
sends only 0, 1 and 2. The client clamps each other value to the range `[0, 2]`.

The stand counter `t` of a polar bear is an `f32` value. It is 0 when the client adds the entity.
In each tick of the polar bear, `t` increases by 1 while the standing flag (index 18) is true, to
at most 6. In each other tick, `t` decreases by 1, to at least 0. The seat of a tick uses the
value of `t` after the change of that tick (CENTS-RIDE-007, item 5).

The client computes the factor of the polar bear with `binary32` operations in this order:

1. The client divides `t` by 6.0f.
2. The client adds 1.0f to the quotient.

A product of `t` and the constant `f32(1 / 6)` gives a different factor for `t = 5`. A `binary64`
computation gives a different factor for `t = 5` too. The table gives each factor:

| `t` | 0 | 1 | 2 | 3 | 4 | 5 | 6 |
|-----|---|---|---|---|---|---|---|
| Factor (bits of the `binary32` value) | no factor | `0x3F955555` | `0x3FAAAAAB` | `0x3FC00000` | `0x3FD55556` | `0x3FEAAAAA` | `0x40000000` |

The stand changes only the height of the box, so the width of CENTS-RIDE-011, item 9, does not
depend on `t`. A server does not keep `t`, so the server seat on a standing polar bear has the
factor 1.

- **Postconditions:** the points of an entity change when its pose, its baby flag, its scale or a
  listed entity data value changes. The next seat position uses the new points.

Provenance: `source_suggested_black_box_confirmed` for the adult points of `pig`, `chicken`,
`happy_ghast`, `llama`, `strider`, `horse`, `cushion` and the minecarts, for the vehicle points of
`zombie` and `mannequin`, and for the factor 2 of `minecraft:scale` (CENTS-E12). It is also
`source_suggested_black_box_confirmed` for the vehicle point of an adult `piglin`, for the
`mannequin` in the poses `crouching`, `swimming` and `sleeping`, for the small and the marker
armor stand, and for the factors of `phantom`, `pufferfish` and `shulker` at their values in
CENTS-E13. It is `source_suggested` for the other rows, and for the initial values and the order
of `q` and `t`. Kind: semantic. Confidence: high for the tables; medium
for the factors of the state.

### CENTS-RIDE-010: Box, eye height and points of a baby

- **Inputs:** a baby (CENTS-RIDE-009, item 4); the age scale `g` of its type.
- **Behavior:**
  1. A type of the first table below has a baby box. The baby box replaces the box, the eye height
     and all points of the type. A point that the row does not give has the default of
     CENTS-RIDE-009, item 2.
  2. A type of the second table scales its adult box and all its adult points by the factor of
     the row, as CENTS-RIDE-009, item 6, states.
  3. Each other type scales its adult box, its adult eye height and all its adult points by `g`. A
     `sulfur_cube` is an exception: the baby flag does not change its box and its eye height. Only
     its size (CENTS-RIDE-009, item 5) and `s` change them.
  4. The age scale `g` is 0.5f, except: `turtle` 0.3f, `dolphin` 0.65f, `camel` and
     `camel_husk` 0.6f, `goat` 0.55f, `happy_ghast` 0.2375f, `armadillo` 0.6f.
  5. In items 2 and 3, the width of the baby box is `f32(w · k)` and the height is `f32(h · k)`.
     `w` and `h` are the width and the height of the type (`entity_types.json`). `k` is the
     factor of the row or `g`. The factors of the state and the factor `s` of CENTS-RIDE-009,
     item 5, apply after that. The eye height is the value of the row, or `f32(e · k)` when the
     row gives `type · k`. `e` is the eye height of the type (`entity_types.json`).
- **Notation:** in the column "Box", `a × b` gives the width `a` and the height `b`. The text
  `type · k` is the box `f32(w · k) × f32(h · k)` of item 5, with `w` and `h` of the type of
  the row. In the column "Eye height of the baby", `type · k` is `f32(e · k)`, with `e` of the
  type of the row.

Baby boxes:

| Types | Box | Eye height | Passenger point of the baby | Vehicle point of the baby |
|-------|-----|------------|-----------------------------|---------------------------|
| `pig` | `0.45f × 0.45f` | `0.40625f` | `0.5f` | default |
| `nautilus` | `type · 0.5f` | `type · 0.5f` | `0.5f` | default |
| `squid`, `glow_squid` | `0.5f × 0.5f` | `0.37f` | `0.5f` | default |
| `cow`, `mooshroom` | `0.45f × 0.7f` | `0.69f` | `0.75f` | default |
| `sheep` | `0.45f × 0.65f` | `0.65625f` | `0.5625f` | default |
| `panda` | `type · 0.5f` | `0.28125f` | `0.5625f` | default |
| `chicken` | `0.3f × 0.4f` | `0.28125f` | `0.375f` | default |
| `fox` | `type · 0.6f` | `0.34375f` | `0.375f` | default |
| `goat` | `0.45f × 0.65f` | `0.59375f` | `0.53125f` | default |
| `wolf` | `0.3f × 0.425f` | `0.34375f` | `0.4375f` | default |
| `ocelot`, `cat` | `0.3f × 0.35f` | `0.34375f` | `0.3125f` | default |
| `dolphin` | `type · 0.65f` | `0.09375f` | `0.3125f` | default |
| `polar_bear` | `0.7f × 0.7f` | `0.34375f` | `0.625f` | default |
| `axolotl` | `0.375f × 0.21f` | `0.09375f` | `0.1875f` | default |
| `hoglin`, `zoglin` | `0.75f × 0.85f` | `0.625f` | `0.875f` | default |
| `strider` | `0.45f × 0.85f` | `0.4375f` | `0.65625f` | default |
| `rabbit` | `0.24f × 0.4f` | `0.39f` | `0.4f` | default |
| `villager` | `0.49f × 0.98f` | `0.63f` | `0.98f` | default |
| `zombie`, `frostbite`, `drowned` | `0.49f × 0.98f` | `0.775f` | `0.98f` | `0.1875f` |
| `husk` | `0.49f × 0.98f` | `0.825f` | `0.98f` | `0.1875f` |
| `zombified_piglin`, `piglin` | `0.49f × 0.98f` | `0.78f` | `0.98f` | `0.1875f` |
| `zombie_villager` | `0.49f × 0.98f` | `0.67f` | `0.98f` | `0.125f` |
| `turtle` | `type · 0.3f` | `type · 0.3f` | `(0, 0.4f, −0.25f) · 0.3f` | default |
| `horse` | `type · 0.7f` | `type · 0.7f` | `(0, f32(1.6f − 0.125f), 0) · 0.7f` | default |
| `zombie_horse`, `skeleton_horse` | `type · 0.7f` | `type · 0.7f` | `(0, f32(1.6f − 0.25f), 0) · 0.7f` | default |
| `llama`, `trader_llama` | `type · 0.5f` | `type · 0.5f` | `(0, f32(1.87f − 0.25f), −0.3f) · 0.5f` | default |
| `donkey` | `type · 0.5f` | `type · 0.5f` | `(0, 1.53125f, −0.3125f) · 0.5f` | default |
| `mule` | `type · 0.5f` | `type · 0.5f` | `(0, f32(1.6f + 0.03125f), −0.3125f) · 0.5f` | default |

In the point columns, `P · k` is the `f64` product of each coordinate of `P` and the widened
factor `k`. A point that the table gives as a number is the point of the baby box. The factor of
the box does not multiply it again.

Scaled boxes:

| Types | Factor of the box and of the points | Eye height |
|-------|-------------------------------------|------------|
| `happy_ghast` | 0.2375f | `0.46875f` |
| `armadillo` | 0.6f | `0.21875f` |
| `armor_stand` | 0.5f | `0.9875f` |

The camels have their boxes and their eye heights in CENTS-RIDE-012.

Thus the vehicle point of a baby `happy_ghast` is `(0, −0.5f · 0.2375f, 0)`, about
`(0, −0.11875, 0)`. A baby horse has the width `f32(1.3964844f · 0.7f)`, and a baby `bee` has
the width `f32(0.55f · 0.5f)`. The eye height of a baby sheep is more than the height of its box.

- **Postconditions:** a baby with the scale `s` has the points of this rule, multiplied by `s`
  (CENTS-RIDE-009, item 5).

Provenance: `source_suggested_black_box_confirmed` for the box and the eye height of each row of the
two tables, and for item 3 with `bee` and `sniffer` (CENTS-E19;
`tools/vanilla-server/experiments/mob-sizes-and-moves/record/mob_sizes_and_moves.json`). It is also
`source_suggested_black_box_confirmed` for the points of the babies of `pig`, `horse`, `donkey`,
`zombie` and `camel` (CENTS-E12). It is `source_suggested` for the points of the other rows. Kind: semantic. Confidence: high.

### CENTS-RIDE-011: Vehicles with their own seat rule

- **Inputs:** a vehicle `V` of a type below; its passenger `E` with the index `i`; the count `n`
  of the passengers; the scale `s` and the age scale `g` of `V`. Let `sc = f32(s · g)` for a baby
  and `sc = s` for an adult.
- **Behavior:**
  1. **Boats and rafts** (each type of the tag `minecraft:boat`, each `<wood>_chest_boat`,
     `minecraft:bamboo_chest_raft`): the point is `(0, r, z)`. `r` is `f32(h / 3)` for a boat and
     a chest boat, and `f32(h · 0.8888889f)` for a raft and a chest raft, with `h` the type
     height. With the heights of `entity_types.json`, `r` is 0.1875 and 0.5.
     - When `n` is 1 or less, `z` is 0 for a boat and a raft, and 0.15f for a chest boat and a
       chest raft.
     - When `n` is more than 1, `z` is 0.2f for `i = 0` and −0.6f for each other index. Then,
       when `E` is an animal (list below), `z` becomes `f32(z + 0.2f)`.
  2. **Minecarts** (the seven types of CENTS-RIDE-009): the point is `(0, 0.1875f, 0)`. When `E`
     is a `villager` or a `wandering_trader`, the point is `(0, 0, 0)`.
  3. **Camels** (`camel`, `camel_husk`): the point is `(0, f32(b), f32(z · sc))`. `z` is 0.5f.
     When `n` is more than 1 and `i` is more than 0, `z` is −0.7f. When `n` is more than 1 and
     `E` is an animal, `z` becomes `f32(z + 0.2f)`. Item 7 gives `b`.
  4. **Horse types** (`horse`, `donkey`, `mule`, `skeleton_horse`, `zombie_horse`): the client
     adds a stand term to the point after the turn. It does these steps:
     1. It turns the point of CENTS-RIDE-009 or CENTS-RIDE-010 by the yaw of `V`
        (CENTS-RIDE-008, item 5).
     2. It makes the term `(0, 0.15 · u · sc, −0.7 · u · sc)`. Each coordinate is an `f64`
        product from left to right, with `u` and `sc` widened to `f64`. `u` is the stand value
        of item 8, before its update in this tick.
     3. It turns the term by the yaw of `V` in the same way.
     4. It adds the turned term to the turned point of step 1, in `f64`. The sum is the turned
        passenger point of CENTS-RIDE-008, item 4. CENTS-RIDE-008, item 2, does not turn it again.
     The llamas do not have this term.
  5. **Strider**, on the client only: the client adds
     `f32(f32(0.12f · cosT(f32(w · 1.5f)) · 2.0f · min(0.25f, v)) · sc)` to `y`. `w` is the
     product `x · k` of the walk accumulator, and `v` is its speed (CENTS-WALK-001), both current
     values. A server adds no term, so the server seat and the client seat differ while the
     strider walks.
  6. **Cube mobs** (`slime`, `magma_cube`, `sulfur_cube`): the point is
     `(0, D − 0.015625 · n_s · sc, 0)` in `f64`. `D` is the height of the current box
     (CENTS-RIDE-009, item 5), and `n_s` is the size (index 18).
  7. **Body anchor `b` of a camel:**
     1. Let `D` be the height of the current box (CENTS-RIDE-012).
     2. The camel sits when the last pose tick (index 20) is less than 0. Let
        `t = T − |last pose tick|`, with `T` the game time of the client
        (`client-weather-time.md`, section 0.1, "Game time"). Before the first `set_time` of a
        play session, `T` is 0 (CWT-RST-001). A `respawn` does not reset `T` (CWT-RST-002). When
        `t` is less than 0, the camel is in a transition with `q = 0` (item 6).
     3. Let `H = f32(sc · 1.43f)`, `G = f32(H − f32(sc · 0.2f))` and `B = f32(H − G)`. All
        operations of items 3 and 6 are `f32` operations, and `lerp` is the `f32` linear
        interpolation of section 0.1.
     4. Let `b = D − 0.09375` for a baby and `b = D − 0.375` for an adult, in `f64`. Each increase
        below adds an `f32` value to `b` in `f64`.
     5. Let `L = 40` when the camel sits, and `L = 52` when it stands. When `t < L`, the camel is
        in a transition. Let `front` be true when `i = 0`.
     6. In a transition: let `half` be 28 when it sits, 24 when it stands and `front` is true, and
        32 in the other case. Let `flex` be 0.5f or 0.1f when it sits, and 0.6f or 0.35f when it
        stands; the first value applies when `front` is true. Let `q = clamp(f32(t), 0, L)` and
        `F = f32(H − f32(flex · G))`. Let `part` be `q / half` when `q < half`, and
        `(q − half) / (L − half)` in the other case, in `f32`.
        - When it sits: `b` increases by `lerp(part, H, F)` when `q < half`, and by
          `lerp(part, F, B)` in the other case.
        - When it stands: `b` increases by `lerp(part, B − H, B − F)` when `q < half`, and by
          `lerp(part, B − F, 0)` in the other case.
     7. When it sits and is not in a transition, `b` increases by `B`.
  8. **Stand value `u` of a horse type:** `u` is 0 when the client adds the entity. In each tick
     of the entity, in `f32`: when the standing bit (index 18, bit `0x20`) is set,
     `u ← min(1, u + ((1 − u) · 0.4f + 0.05f))`. Otherwise
     `u ← max(0, u + ((0.8f · u · u · u − u) · 0.6f − 0.05f))`, with the products from left to
     right.
  9. **A spider as a passenger:** when the width of the box of `V` is less than or equal to the
     width of the box of the spider, the vehicle point of the spider is `(0, 0.3125 · s_E, 0)`.
     For a `cave_spider`, it is `(0, 0.21875 · s_E, 0)`. `s_E` is the scale of the spider.
     In the other case, CENTS-RIDE-009 applies. Each width is the `f32` width of the current box
     (CENTS-RIDE-009, item 5), with each factor of the state and the factor `s`. The width of a
     baby `V` comes from its baby box or its scaled box (CENTS-RIDE-010). The width of a camel
     comes from item 7. The comparison is an `f32` comparison.
- **Animals** for items 1 and 3: `armadillo`, `axolotl`, `bee`, `camel`, `camel_husk`, `cat`,
  `chicken`, `cow`, `donkey`, `fox`, `frog`, `goat`, `happy_ghast`, `hoglin`, `horse`, `llama`,
  `mooshroom`, `mule`, `nautilus`, `ocelot`, `panda`, `parrot`, `pig`, `polar_bear`, `rabbit`,
  `sheep`, `skeleton_horse`, `sniffer`, `strider`, `trader_llama`, `turtle`, `wolf`,
  `zombie_horse`, `zombie_nautilus`.
- **Postconditions:**
  - A boat with a pig at index 0 and an armor stand at index 1 has the points `(0, 0.1875, 0.4f)`
    and `(0, 0.1875, −0.6f)`.
  - A camel that stands with no transition has `b = 2.375 − 0.375 = 2.0` at the scale 1.
  - A camel with the default last pose tick 0 (CENTS-DATA-007) has `t = T`. Before the first
    `set_time`, `t` is 0, so the camel is at the start of the stand transition, and `b`
    increases by `B − H`. A vanilla server sends `set_time` right after `login` (CWT-RST-001), so
    this case occurs only when a server adds a camel before its first `set_time`.
  - A horse that does not stand has `u = 0`, so the horse term is 0.
  - The client can set the standing bit of a horse itself while the local player controls the
    horse. The control of a vehicle is out of scope (section 17).

Provenance: `source_suggested_black_box_confirmed` for the boat, the chest boat, the raft, the
minecart with a `villager`, the camel that stands, sits, carries two passengers or is a baby, the
slime and the spider (CENTS-E12); `source_suggested` for the transitions of a camel, the stand
value of a horse and the term of the strider. Kind: semantic. Confidence: high
for the confirmed rows; medium for the others.

### CENTS-RIDE-012: Entity box and eye height

- **Inputs:** the type of an entity; its pose; its baby flag; its entity data; its scale `s`.
- **Behavior:**
  1. The dimensions of an entity are its width, its height, its eye height and its fixed flag. One
     order gives all of them, for each type and for each reader:
     1. The base. It is the row of the table below that applies. When no row applies, it is the
        box and the eye height of CENTS-RIDE-010 for a baby, and those of the type
        (`entity_types.json`) for an adult.
     2. The factor of the state (CENTS-RIDE-009, third table). The factor of the height also
        multiplies the eye height.
     3. The scale `s`. It multiplies the width, the height and the eye height.
  2. A base with the fixed flag stops after step 1. The factor of the state and `s` do not apply.
  3. Each product is an `f32` product, in the order of item 1.
  4. An entity that is not a living entity has the dimensions of its type. The baby flag, the state
     and `s` do not apply. These types are exceptions:
     - `area_effect_cloud` has the width `f32(2 · r)`, with `r` its radius (index 8). Its height is
       0.5, and its eye height is 0.425.
     - `interaction` has the box and the eye height of CENTS-DATA-006.
     - An item frame has the box of `still-entity-data.md`, SED-FRM-003.

     A boat, a minecart and an arrow have no exception. Their yaw and their state change nothing.
  5. The box has the dimensions of item 1. The box of a `shulker` is an exception. It is a cube with
     the side `s`, which has its bottom centre at the position. The cube is longer by `P · s` on the
     side opposite to the attach face (index 16). `P` is `0.5 − 0.5 · sin((0.5 + q) · π)`, with `q`
     the peek amount of CENTS-RIDE-009. `P` is 0 for a closed shulker and 1 for a fully open one.
     The sine is the table sine of `numeric.md`, NUM-TRIG-003. Its angle is the `f32` product
     `(0.5 + q) · π`, widened to `f64`. The other steps are `f32` steps.
  6. The box and the eye height change as soon as the pose, the baby flag, the scale, the size or
     the attach face changes. The box of a shulker follows `q` in the same tick. The box and the eye
     height of a `polar_bear` use the `t` of the end of the previous tick. The seat of
     CENTS-RIDE-007 is not one tick late.

Bases that replace the dimensions of the type and of a baby:

| Entity | Width × height | Eye height | Fixed |
|--------|----------------|------------|-------|
| each living entity in the pose `sleeping` | `0.2f × 0.2f` | `0.2f` | yes |
| `player`, `mannequin` | the row of the pose in `entity-physics.md`, PHY-BOX-004 | the same row | the same row |
| `armor_stand` with the marker flag | 0 × 0 | 0 | yes |
| `warden` in the pose `digging` or `emerging` | the type width × 1 | `0.85f` | yes |
| `sniffer` in the digging state, adult | the type width × `f32(1.75f − 0.4f)` | `0.81f` | no |
| `sniffer` in the digging state, baby | the row above × 0.5f | `f32(0.81f · 0.5f)` | no |
| `camel`, `camel_husk` in the pose `sitting`, adult | the type width × `f32(2.375f − 1.43f)` | `0.845f` | no |
| `camel` in the pose `sitting`, baby | `0.95f × 0.425f` | `0.41f` | no |
| `camel` in each other pose, baby | `0.95f × 1.4f` | `1.38f` | no |

- **Postconditions:**
  - One box serves the target of the crosshair (`client-block-breaking.md`, CBK-TGT-009), the
    in-water flag (CENTS-FLAG-002) and the culling (`client-entity-render.md`, CEREN-VIS-002). The
    first two use the box at the position of the tick. The culling uses it at the frame position.
  - A slime of the size 4 has the width and the height 2.08 and the eye height 1.3. Its light comes
    from the block at that height, not from the block at 0.325.
  - A slime of the size 1 with `s = 4` has the same dimensions as a slime of the size 4 with
    `s = 1`.
  - The eye height of a baby pig is 0.40625. The product of the adult eye height 0.765 and the
    factor 0.5 is not the eye height.
  - An open shulker has a longer box. The client can target the part above the closed shell, and the
    server has the same box.
  - A polar bear that stands has a box of twice its height on the client. A server keeps no `t`
    (CENTS-RIDE-009), so the box of the server does not change.

Provenance: `source_suggested`. The fixture `player_dimensions.json` confirms the rows of a player
(PHY-BOX-004). Kind: semantic. Confidence: high for the eye height; medium for the box of a shulker
and of a polar bear. Experiment: CENTS-E18.

---

## 18. Intentional deviations

### CENTS-DEV-001: Collision test of a moved path

CENTS-INTERP-004, item 1, moves the path only when the moved entity box has no collision. A
client that has no collision shapes of blocks yet can treat the test as passed. The difference
is visible only when a snap during a path puts the entity into a block.

Provenance: `design`. Reason: the client has no block collision shapes yet.

### CENTS-DEV-002: No removal of an orb at the client age 6000

- **Rule**: CENTS-SIM-002. The client does not remove an orb by its age. Only
  `minecraft:remove_entities` and the removal below the world remove it.
- **Reference**: the vanilla client removes an orb when the age of its own step reaches 6000.
  That age counts only the ticks of the client since the add. The server removes the orb at its
  own age 6000 and sends `minecraft:remove_entities`. CENTS-E4 (section 21) shows the reference
  behaviour.
- **Visible to the client**: yes. When the client ticks an orb that the server keeps, for
  example an orb that the server does not tick, the vanilla client shows the orb disappear. The
  orb comes back only when the server adds it again. The client of mcrs keeps the orb.
- **Test**: a differential test ignores an orb that the vanilla client removes at its client age
  6000 while the server keeps it.

Provenance: `design`. Reason: decision of the owner.

### CENTS-DEV-003: No new rotation for a passenger that stays

- **Rule**: CENTS-RIDE-003, item 1.
- **Reference**: the vanilla client gives the rotation of the vehicle to each passenger that a
  `minecraft:set_passengers` for a horse type names. This includes a passenger that already rode
  the vehicle. When a second player mounts a camel, the first passenger thus gets the previous head
  yaw and the previous pitch of the camel.
- **Reason**: the rotation aligns a new rider with its mount. A passenger list that the server
  sends again does not start a ride.
- **Visible to the client**: yes. On the vanilla client, the view of the first passenger of a camel
  can jump when a second player mounts. The client of mcrs keeps the view.
- **Bug reference**: none.
- **Test**: a differential test ignores the rotation of a passenger that rode the vehicle before the
  packet.

Provenance: `design`. Reason: the default kind for an accident of the reference.

### CENTS-DEV-004: A stopped entity stands still

- **Rule**: CENTS-TIME-001, items 4 and 5.
- **Reference**: the vanilla client uses `pt` = 1 only for an entity that the frozen world stops.
  While the world runs normally, it uses the usual `pt` for each entity. An entity that does not tick
  keeps its previous values and its current values. In each tick interval, its image thus moves from
  the previous values to the current values, and then jumps back. This repeats 20 times each second.
  It applies to the position, the angles, the walk values, the death time and the entity clock.
  The camera of a local player that rides a stopped vehicle jumps in the same way. The amplitude is
  the movement of the last tick of the entity.
- **Reference, in a frozen world**: the vanilla client uses `pt` = 1 for a passenger that is not a
  player and that rides beside a player. That passenger ticks, so it moves in steps of one tick. The
  client of mcrs shows a smooth movement.
- **Reason**: an entity that does not tick has no movement. A player expects that it stands still, as
  in a frozen world.
- **Visible to the client**: yes. An example is a boat with the local player that moves into a chunk
  that is not loaded. The view of the vanilla client shakes until the chunk arrives. The view of the
  client of mcrs stands still.
- **Bug reference**: none.
- **Test**: a differential test compares the state after each tick of a stopped entity. It does not
  compare a frame of that entity between two ticks.

### CENTS-DEV-005: The in-water flag of an arrow in the ground

- **Rule**: CENTS-FLAG-002, with the row of the arrows of `entity-fluids.md`, FLD-DET-004.
- **Reference**: an `arrow`, a `spectral_arrow` and a `trident` in the in-ground state have no fluid
  test. They keep the flag of their last test.
- **This client**: such an entity has a fluid test in each tick, also in the in-ground state.
- **Reason**: the old flag is an accident of the tick order of the reference. A player expects the
  flag of the water that is around the arrow.
- **Visible to the client**: no for the vanilla models, which do not read the flag of an arrow. A
  resource pack that reads `is_in_water` sees a difference only when the water around the arrow
  changes.
- **Bug reference**: none.
- **Test**: a differential test does not change the water around an arrow in the in-ground state.

Provenance: `design`. Reason: the default kind for an accident of the reference.

---

## 19. Known vanilla quirks

### CENTS-QRK-001: Point size of an interaction from the size flag

- **Rule**: CENTS-DATA-006, items 3 to 6.
- **Observer**: the server and the vanilla client. The vanilla server puts the passenger of an
  interaction at the passenger point of its own point size. That point size also stays `0 × 0`
  until the server changes the width, the height or the pose. A vanilla server does not send an
  entry with the value 1.0. Thus an interaction of the size `1 × 1` carries its passenger at its
  own position on the server and on the vanilla client (CENTS-E13). Without the quirk, the client
  of mcrs shows the passenger 1 block higher than the server puts it. The camera of a local player
  that rides the interaction is then also 1 block higher.
- **Decision**: the owner decided that the client follows the reference, so that the seat on the
  client agrees with the seat on the server.
- **Bug reference**: none.

---

## 20. Unresolved

- The rotation that a vehicle gives to its passenger in each tick. A boat turns a passenger by
  the change of its own yaw and limits the yaw of that passenger. A horse type and a chicken set
  the body yaw of a living passenger (`mob-animals.md`, ANIM-TYPE-002). CENTS-RIDE-008 does not
  need these rotations, because the seat position does not depend on the yaw of the passenger.

---

## 21. Experiments

Each experiment uses a scene of `tools/scenes/` in the format of
`pig_idle.json`: a flat world and the scene commands below. The command
is `./gradlew :client-capture:captureClientFrames -PoracleOut=<directory> -Pscene=<name>` in
`tools/vanilla-oracle/`.

### CENTS-E1: Step through air of the four types

Steps:

1. `tp Capture 24.5 -50 24.5`, then `gamerule minecraft:tnt_explodes false`.
2. `summon minecraft:item 4.5 -50 4.5 {Item:{id:"minecraft:stone",count:1},Motion:[0.2d,0.3d,0.1d],PickupDelay:32767}`.
3. `summon minecraft:falling_block 8.5 -45 4.5 {BlockState:"minecraft:sand",Time:1}`.
4. `summon minecraft:tnt 4.5 -50 8.5 {fuse:60,Motion:[0.1d,0.4d,0.0d]}`.
5. `summon minecraft:experience_orb 8.5 -50 8.5 {Value:3,Motion:[0.0d,0.2d,0.1d]}`.
6. Wait 120 ticks. Replay the packets with CENTS-SIM-001 to CENTS-SIM-004, and compare each
   position with the entity rows.

### CENTS-E2: Teleport of an item and an orb

Steps:

1. `tp Capture 40.5 -50 24.5`.
2. Summon an item and an orb with `NoGravity:1b` at `4.5 -55 4.5` and `4.5 -55 8.5`.
3. Teleport both with `/tp` by 10 blocks on X, then by 70 blocks on X. Each `/tp` sends
   `minecraft:teleport_entity`.

### CENTS-E3: Velocity of an item

Steps:

1. `tp Capture 24.5 -50 24.5`.
2. `summon minecraft:item 4.5 -55 4.5 {Item:{id:"minecraft:stone",count:1},NoGravity:1b,PickupDelay:32767}`.
3. Wait 20 ticks, then `data merge entity @e[type=minecraft:item,limit=1] {Motion:[0.0d,0.0d,0.3d]}`.
4. Wait 40 ticks.

### CENTS-E4: Orb age and removal below the world

Steps:

1. `tp Capture 24.5 -50 24.5`, then `fill 8 -64 20 9 -61 20 minecraft:air` (a hole through the
   floor of the world).
2. `summon minecraft:experience_orb 4.5 -60 4.5 {Value:3,Age:-10000s}`. The server keeps this
   orb for 16000 ticks.
3. Summon an item at `8.5 -58 20.5` with `PickupDelay:32767`, and an orb at `9.5 -58 20.5`. Both
   fall through the hole.
4. Wait 6150 ticks.

### CENTS-E5: Decay of the velocity of a living entity

Steps: summon a pig with `NoAI:1b` in the air with `NoGravity:1b`. Set its `Motion` to
`[0.0d,0.0d,0.5d]` with `data merge`. Record the client velocity in each tick. Expected result:
the velocity is multiplied by 0.98 in each tick with no interpolation, and an axis below 0.003
becomes 0 (CENTS-VEL-002).

### CENTS-E6: Absent chunk data

Steps: put an item on a floor at the edge of the loaded chunks of the client, with a velocity
toward a chunk that the client has not loaded and the server has. Record the rows. Expected
result: the item falls in the chunk that is not loaded, and the next update corrects it
(CENTS-SIM-005).

### CENTS-E7: Velocity of another player

Steps: connect a second client. Give the second player a knockback. Record the velocity of that
player on the first client in each tick. Expected result: the velocity reaches the value of the
packet in 3 ticks (CENTS-VEL-003).

### CENTS-E8: Interpolation length of each type

Steps: summon a `zombie`, an `armor_stand`, a `shulker`, an `oak_boat`, a `minecart`, a
`block_display` with `teleport_duration:10` and a second player, each with `NoGravity:1b` where the
type has it. Move each one by 2 blocks on X with `/tp`, and the second player with a walk. Record
the rows. Expected result: each entity reaches the new position after the `N` ticks of
CENTS-INTERP-005. The `shulker` reaches it in the first update.

### CENTS-E9: Passenger lists

Steps:

1. `tp Capture 24.5 -50 24.5`.
2. Summon an `oak_boat` at `4.5 -60 4.5` with the tag `v`. Summon two pigs with `NoAI:1b` near
   it, with the tags `a` and `b`.
3. `ride @e[tag=a,limit=1] mount @e[tag=v,limit=1]`, then the same command for `b`.
4. `ride @e[tag=a,limit=1] dismount`, then `ride @e[tag=a,limit=1] mount @e[tag=b,limit=1]`.
5. Move away until the client removes the three entities, then come back.
6. `kill @e[tag=v]`.
7. Record each `minecraft:set_passengers` with its bytes, and the vehicle and the passenger list
   of each client entity after each packet and each tick.

Expected result: the lists of CENTS-RIDE-002 after each packet. In step 5, the relations form
again when the second entity of each pair arrives (CENTS-RIDE-006). In step 6, `b` has no vehicle
and `a` still rides `b` (CENTS-RIDE-005). The position of each passenger after each tick is its
seat position (CENTS-RIDE-007).

### CENTS-E10: The local player mounts

Steps:

1. Summon a `horse` with `Tame:1b`, `Rotation:[90f,20f]` and `NoAI:1b`. Look at yaw 0 and pitch 0.
2. `ride Capture mount @e[type=horse,limit=1]`. Record the yaw, the previous yaw, the pitch and the
   head yaw of the local player after the packet, the overlay message and the sounds.
3. Dismount. Repeat steps 1 and 2 with an `oak_boat`, an `oak_chest_boat`, a `minecart`, a
   `happy_ghast` and a `cushion` in place of the horse.

Expected result: the horse gives the yaw 90 and the pitch 20 with no turn (CENTS-RIDE-003). A boat
gives its yaw, and the pitch stays 0 (CENTS-RIDE-004). Each mount shows `mount.onboard`, and the
cushion shows `mount.sit`. The minecart and the happy ghast start their riding sounds.

### CENTS-E11: Teleport of a removed vehicle

Steps:

1. Connect the vanilla client to a test server that sends these packets in this order:
   `minecraft:add_entity` of an `oak_boat` with the id 1000; `minecraft:set_passengers` with the
   vehicle 1000 and the id of the local player; `minecraft:remove_entities` with 1000;
   `minecraft:teleport_entity` with the id 1000 and the absolute position `100 80 100`.
2. Record the position and the previous position of the local player after the last packet.

Expected result: the local player is at `100 80 100`, and the previous position is the same
(CENTS-RIDE-005, item 5).

### CENTS-E12: Seat positions on a server

This experiment uses the vanilla server, not the vanilla client. Its input is
`tools/vanilla-server/experiments/seat/commands.txt`. The README of that directory gives the
command.

Steps:

1. Summon each vehicle of the input with `NoGravity:1b`, a fixed yaw and its passengers. The
   input has these cases: a minecart with an armor stand, a villager and a mannequin; an
   `oak_boat` at yaw 90 with a pig and an armor stand; an `oak_boat` at yaw 0 with two armor
   stands; an `oak_chest_boat`; a `bamboo_raft`; an adult pig, a baby pig and a pig with the
   scale 2; a chicken at yaw 90; a `happy_ghast` with two passengers; a zombie, a baby zombie and
   a spider on a pig; a camel that stands, a camel that sits, a camel with an armor stand and a
   pig, and a baby camel; a slime of the size 3; a strider; a llama at yaw 30; an adult horse, a
   baby horse and a baby donkey; a cushion.
2. Wait 3 seconds.
3. Summon a marker at the position of each passenger, and print the position of the marker. The
   saved position of a passenger holds the `x` and the `z` of its vehicle, so the marker is
   necessary.

Result: each position is the seat position of CENTS-RIDE-008 to CENTS-RIDE-011, with
the term of the strider at 0 and the stand value of each horse at 0. Example: the passenger of
the llama at yaw 30 is at `x + 0.1499917…` and `z − 0.2598124…`, with the sine table.

The client applies the same rules. A capture of the vanilla client near each case shows the
client side, and the term of the strider while it walks.

### CENTS-E13: Seats that depend on entity data, on a server

This experiment uses the vanilla server, as CENTS-E12 does. Its input is
`tools/vanilla-server/experiments/seat-entity-data/commands.txt`. The README of that directory
gives the command.

Steps:

1. Summon each vehicle of the input at `y = 101` with `NoGravity:1b`, the yaw 0 and one armor
   stand as the passenger, except where a case names another passenger. The cases are:
   1. an `interaction` with no size; with the height 2.0; with the width 1.0 and the height 1.0;
   2. a pig with a baby `piglin`; a pig with an adult `piglin` with
      `IsImmuneToZombification:1b`; a pig with a small armor stand;
   3. a small, a marker, and a small marker `armor_stand`;
   4. a `mannequin` in the poses `crouching`, `swimming` and `sleeping`;
   5. a `pufferfish` with the puff state 0; a `shulker` with no data; a `phantom` of the size 4.
2. Wait 3 seconds.
3. Summon a marker at the position of each passenger, and print the position of the marker.

Result: the height of the passenger above its vehicle is:

| Case | Height |
|------|--------|
| `interaction` with no size; with the width 1.0 and the height 1.0 | 0 |
| `interaction` with the height 2.0 | 2.0 |
| pig with a baby `piglin` | `0.86875f − 0.1875f` |
| pig with an adult `piglin` | `0.86875f − 0.7f` |
| pig with a small armor stand | `0.86875f` |
| small `armor_stand` | `0.9875f` |
| marker `armor_stand`; small marker `armor_stand` | 0 |
| `mannequin`: `crouching`, `swimming`, `sleeping` | 1.5, `0.6f`, `0.2f` |
| `pufferfish` with the puff state 0 | `0.35f` |
| `shulker` | 1.0 |
| `phantom` of the size 4 | `0.3375f · 1.6f` |

The interaction rows confirm the seat of CENTS-DATA-006 with no entry 8 or 9 and with an entry 9
alone.

### CENTS-E14: Entity data at the add

The scene `tools/scenes-entity-data/entity_data_defaults.json` summons each entity with `NoAI:1b`
and these data:

1. a baby `zombie`, `husk`, `drowned`, `frostbite`, `zombie_villager`, `zombified_piglin`,
   `zoglin` and `piglin`; an adult `piglin` with `IsImmuneToZombification:1b`;
2. an `armor_stand` with `Small:1b`, with `Marker:1b`, and with no flag;
3. an `interaction` with the width 2.0 and the height 3.0, with no size, and with the height 3.0;
4. a `phantom` of the size 0 and 3; a `slime` of the sizes 1 and 3; a `magma_cube` and a
   `sulfur_cube` of the size 1;
5. a `shulker`, a `pufferfish` with the puff state 0, a `salmon` of the type `medium` and
   `small`, a `sniffer`, a `camel` and a `polar_bear`, each with no other data.

Steps:

1. Run the scene with the command of section 21. Set `-PsceneDir` to the directory of the scene.
2. Record the `minecraft:set_entity_data` that follows each `minecraft:add_entity`.

Result:

- Each baby of the zombie types and the `zoglin` has the entry `(16, true)`. The baby `piglin` has
  `(17, true)` and no entry 16. The adult `piglin` has `(16, true)` and no entry 17.
- The armor stands have `(15, 1)`, `(15, 16)` and no entry 15.
- The interactions have `(8, 2.0)` and `(9, 3.0)`; no entry 8 or 9; and `(9, 3.0)` alone.
- The phantom of the size 3 has `(16, 3)`. The slime of the size 3 has `(18, 3)`. The `small`
  salmon has `(17, 0)`.
- No other entity has an entry of the table of CENTS-DATA-007.

### CENTS-E15: Entities in a chunk that is not loaded

Put a proxy between the vanilla client and the server. The proxy holds back the data of each chunk
with a chunk `x` of 4 or more. These chunks are the held columns. The client thus has no chunk there,
but it receives the entities. After each tick, record the age, the position, the hurt time and the
death time of the local player and of each client entity. Record the frames at 240 Hz.

Steps:

1. Ride an `oak_boat` on ice toward the held columns, with a pig as the second passenger. Continue
   for 40 ticks after the boat enters a held column.
2. While the boat stands in the held column, run `damage Capture 1 minecraft:generic`.
3. Release the held columns.
4. Hold the columns again. Teleport the local player into a held column, out of a vehicle. Run
   `damage Capture 1 minecraft:generic`, wait 20 ticks, then run `kill Capture`.
5. Respawn. Let a second player fly in a held column, above the maximum height of the world.

Expected result:

- In step 1, the boat, the pig and the local player do not tick after the boat enters the held column.
  Their ages do not change. The view of the vanilla client shakes (CENTS-DEV-004).
- In step 2, the hurt time of the local player stays 10. It decreases after step 3.
- In step 4, the hurt time decreases in each tick. The death time increases to 20, and the image rolls.
- In step 5, the age of the second player increases in each tick, and its movement is smooth.

### CENTS-E16: Rotations out of the range of the pitch

A scripted server or a proxy sends the packets to the vanilla client. A vanilla server does not send
them. Read the rotation of the entity on the client after each step.

1. Add a pig with `minecraft:add_entity`. Send `minecraft:entity_position_sync` with the same
   position, the yaw 400 and the pitch 120.
2. Wait 10 ticks. Expected: the yaw 40 and the pitch 90. Send `minecraft:teleport_entity` with each
   relative flag, a zero position and the pitch −40. Wait 10 ticks. Expected: the pitch 50.
3. Send the packet of step 1 again. Then send the teleport of step 2 in the same tick. Wait 10 ticks.
   Expected: the pitch 80.
4. Send `minecraft:teleport_entity` 100 blocks away with the relative pitch flag and the pitch 10.
   Expected: the current pitch is 90, and the previous pitch is 90 in the next frame.
5. Do steps 1 to 3 with an item and with an experience orb. Expected for the item in step 3: the pitch
   50, because an item has no interpolation.

### CENTS-E17: In-water flag on the client

Record the in-water flag of each client entity after each client tick. Do the parts 1 to 3 of
`entity-fluids.md`, E7, with the vanilla client near the pool. Expected:

- the flag of the falling block is false in each tick;
- the flag of an item, a TNT, a minecart and an arrow changes in the tick in which the client moves
  the entity into the water;
- the flag of a pig, a boat and a frog changes in the first tick that starts its test in the water.

### CENTS-E18: Eye height and box by state

Step 1 uses the vanilla server only. The other steps use a vanilla client with the hitboxes on.

1. Freeze the ticks. Summon each baby of CENTS-RIDE-010, each base and each factor of the state,
   with the tag `NoGravity`. For each entity, run
   `execute as <entity> at @s anchored eyes positioned ^ ^ ^ run summon marker`. The `y` of the
   marker less the `y` of the entity is the eye height. For example, it is 1.3 for a slime with
   `Size:3` (the size 4), 0.40625 for a baby pig and 0.8125 for a baby pig with the scale 2.
2. Put a light source so that the light level changes at 1 block above the feet of the slime. The
   slime has the light of the upper block.
3. Summon a shulker with `Peek:100b` and the tag `NoAI`. Aim above its closed shell.
   Expected: the shulker is the target.
4. Make a polar bear stand. Aim above its closed height. Expected: the polar bear is the target.

### CENTS-E19: Sizes, first spawn setup, climb and water drag of mobs, on a server

This experiment uses the vanilla server and a bot, not the vanilla client. Its input is
`tools/vanilla-server/experiments/mob-sizes-and-moves/`. The README of that directory gives the
commands. The record is `record/mob_sizes_and_moves.json` of that directory.

Steps:

1. Summon each baby of CENTS-RIDE-010, a baby `bee`, a baby `sniffer` and a small armor stand at
   `(0, 0, 0)`, with no AI and no gravity.
2. Put a marker at the eyes of the entity, and read the position of the marker.
3. Test with a box selector that the entity is 1E-6 inside its box edge and not 1E-6 outside, on `y`
   and on `x`.
4. Do the parts "First spawn setup", "Climb" and "Water" of the README.

Result of steps 1 to 3: each box and each eye height is the value of CENTS-RIDE-010. In step 4, the
part "First spawn setup" confirms TRK-SUM-011 of `entity-tracking.md`. The part "Climb" records the
velocity of a mob at a wall and in a climbable block. The part "Water" records the velocity of a mob
in still water.
