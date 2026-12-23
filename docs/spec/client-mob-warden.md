# The warden of the client: behavioural specification

Version: see `assets/minecraft/version.json`.

Entity type: `minecraft:warden`.

This document states what the client draws for a warden. The client draws it from the original,
unmodified files of the Bedrock pack (`entity-geometry.md`, EGEO-PACK-004). Those files state the
geometry, the clips and the controllers. This document names the files and states each value that
the client gives to them. `mob-warden.md` states the warden of the server.

## 0. Conventions

### 0.1 Terms

- **Bedrock pack**, **file space**, **bone**, **content error**: as `entity-geometry.md`,
  section 0.1, defines them.
- **Clip**, **controller**, **instance**: as `entity-animation.md`, section 0.1, defines them.
- **Client entity**, **render controller**, **short name**, **layer**: as
  `client-entity-definition.md`, section 0.1, defines them.
- **Entity clock**, **entity event**, **start age**: as `molang-queries.md`, section 0.1, defines
  them.
- **Type artefact**: as `mob-pig.md`, section 0.1, defines it.
- **Pose of the entity**: the value of `query.pose` (`molang-queries.md`, MOLQ-STATE-001).
  This is the pose in the entity data, not the pose of the bones.
- **State clip**: a clip that plays one time for a state of the warden. The state clips are
  `emerge`, `dig`, `roar`, `sniff`, `melee_attack` and `sonic_boom`.
- **Glow layer**: a layer of a render controller of the table in MWARD-LAYER-001, except the first
  row.

### 0.2 Provenance and confidence

The labels of `registry.md`, section 0.3, apply. The kinds of rule are those of `README.md`,
section "Semantics, not accidents". The label `design` of `entity-geometry.md`, section 0.2,
applies. The label `documentation` refers to the files of the Bedrock pack and to the public
Bedrock documentation.

### 0.3 ID prefixes

| Prefix | Subject |
|--------|---------|
| `MWARD-DATA` | the entity data and the entity events of the warden |
| `MWARD-GEO` | the files of the warden |
| `MWARD-CLIP` | the start and the end of a state clip |
| `MWARD-IN` | the values that the client gives to the files |
| `MWARD-LAYER` | the layers of the warden |
| `MWARD-CONST` | constants of the warden that other specifications use |
| `MWARD-DEV` | intentional deviations |

### 0.4 Scope

In scope: the files of the warden, the inputs of the files, the state clips, the layers and the
per-type constants.

Out of scope: the particles, the sounds and the darkness effect. The placement transform, the hurt
colour, the death rotation, the light and the shadow shape are in `client-entity-render.md`.

---

## 1. Entity data and events

### MWARD-DATA-001: Indices of the warden

- **Inputs:** the entity data of a warden (`client-entities.md`, CENTS-DATA-001).
- **Behavior:** the indices 0 to 15 are those of `client-entities.md`, CENTS-DATA-002. The warden
  also has this index:

| Index | Wire type | Default | Meaning | Read by the client |
|-------|-----------|---------|---------|--------------------|
| 16 | `VarInt` (type id 1) | `0` | the anger of the warden, from 0 | no (no visible effect while the heart layer is not drawn) |

  1. The pose of the entity is index 6. A warden has the poses `standing`, `emerging`, `digging`,
     `roaring` and `sniffing`, and each pose that a living entity has.
  2. The data value of the packet `minecraft:add_entity` is `1` for a warden that emerges. The
     entity data of the same bundle gives the pose `emerging`. The client reads the pose only from
     the entity data.
- **Postconditions:** none.

Provenance: `black_box_confirmed` for the index and the wire type (the type artefact, the type
`minecraft:warden`); `source_suggested` for the default, the meaning and the data value. Kind: wire
for the index and the type; semantic for the other parts. Confidence: medium.

### MWARD-DATA-002: Entity events of the warden

- **Inputs:** an entity event of a warden.
- **Behavior:**

| Event | Meaning | Use by the client |
|-------|---------|-------------------|
| 4 | the warden hits with its arms | none: a swing packet of the same tick starts the clip (MWARD-IN-001) |
| 61 | the warden detects a vibration | `query.time_since_last_vibration_detection` |
| 62 | the warden starts a sonic boom | `query.is_sonic_boom` |

  1. The server does not send an event again to a client that sees the warden later. For that
     client, the value is the value with no event.
- **Postconditions:** a warden that comes into view during a sonic boom does not show the boom. The
  next boom shows from its start.

Provenance: `source_suggested`. Kind: wire for the numbers; semantic for the meaning. Confidence:
medium.

---

## 2. Files

### MWARD-GEO-001: The files of the warden

- **Inputs:** the Bedrock pack.
- **Behavior:**
  1. The client entity is `minecraft:warden` of the file `entity/warden.entity.json`. The client
     uses this file, and each file that it refers to, with no edit.
  2. The file refers to these definitions:

| Kind | Identifier |
|------|------------|
| geometry | `geometry.warden` |
| clips | the clips `animation.warden.*` that the map `animations` names |
| clips of other files | `animation.humanoid.base_pose.v1.0` and `animation.humanoid.swimming.v1.0` of `animations/skeleton.animations.v1.0.json` |
| controllers | the controllers `controller.animation.warden.*` that the map `animations` names |
| render controllers | `controller.render.warden` and those of the glow layers |
| image | `textures/entity/warden/warden` |

  3. The warden has no variant and no baby form.
  4. The files decide which clip plays, how clips blend and how long a clip is. No rule of this
     document adds a clip, a condition or a hidden bone.
- **Postconditions:** the warden has the shape and the motion of the warden of Bedrock.

Provenance: `documentation` for 2 and 3; `design` for 1 and 4. Kind: semantic. Confidence: high.

### MWARD-GEO-002: References that have no definition

- **Inputs:** the map `animations` of the client entity `minecraft:warden`.
- **Behavior:**
  1. The Bedrock pack has no definition for `animation.warden.hurt` (the short name `hurt`) and for
     `controller.animation.warden.hurt` (the short name `hurt_controller`).
  2. Each of the two is a content error of one short name. `client-entity-definition.md`,
     CENT-FILE-001, items 4 to 6, states the result.
- **Postconditions:** the missing definitions do not change the picture. No entry of `animate` and no
  controller state of the warden uses the two short names.

Provenance: `documentation`. Kind: semantic. Confidence: high.

### MWARD-GEO-003: Parts of the files that the client ignores

- **Inputs:** the files of MWARD-GEO-001.
- **Behavior:**
  1. The client does not play the sounds and the particles of the files (`entity-animation.md`,
     EANIM-FX-001). It does not evaluate `pre_effect_script`.
  2. The client ignores `enable_attachables`, `spawn_egg`, `sound_effects` and `particle_effects` of
     the client entity (`client-entity-definition.md`, CENT-FILE-001).
- **Postconditions:** a warden that digs or emerges throws no block particles. A sound that the
  server sends in a packet still plays (`client-sound.md`).

Provenance: `design`. Kind: semantic. Confidence: high.

---

## 3. State clips

### MWARD-CLIP-001: The start and the end of a state clip

- **Inputs:** the pose of the entity, the entity events and the swing packets of the warden.
- **Behavior:**
  1. A state clip starts at the time 0 in the first frame in which its input is not 0
     (`entity-animation.md`, EANIM-TIME-001). These are the inputs:

| State clip | Length of the clip | Input | Time for which the server keeps the state |
|------------|--------------------|-------|-------------------------------------------|
| `emerge` | 6.64 s | `query.is_emerging` | 134 ticks (6.7 s) |
| `dig` | 5 s, then its last keyframe | `query.is_digging` | 100 ticks (5 s), then the server removes the warden |
| `roar` | 4.2 s | `query.is_roaring` | 84 ticks (4.2 s) |
| `sniff` | 3.32 s | `query.is_sniffing` | 84 ticks (4.2 s) |
| `sonic_boom` | 3 s | `query.is_sonic_boom` | 60 ticks (3 s) |
| `melee_attack` | 0.33333 s | `variable.attack_time` | 6 ticks (0.3 s) |

  2. A clip that ends before its input becomes 0 adds nothing until the input becomes 0
     (EANIM-TIME-002). The clip does not start again in that time.
  3. The state clip stops in the first frame in which its input is 0, also before its end. The files
     have no cross-fade for these clips.
  4. The client does not compute the end of the state from the length of the clip. The entity data,
     the event duration or the swing duration gives the end.
- **Postconditions:**
  1. The last keyframe of each state clip, except `dig`, gives the rest pose. The end of a full clip
     shows no jump.
  2. A warden that digs stays under the ground until the client removes it.

Provenance: `documentation` for the clips and the lengths; `source_suggested` for the time of each
state; `design` for 4. Kind: semantic. Confidence: medium.

### MWARD-CLIP-002: A warden that comes into view

- **Inputs:** the bundle that adds a warden with the pose `emerging`, `digging`, `roaring` or
  `sniffing`.
- **Behavior:**
  1. The first frame that draws the warden uses the pose of the entity of that bundle. The client
     must not draw a frame with the default pose `standing` first.
  2. The state clip starts at the time 0 in that frame. No packet gives the time that the state has
     already lasted.
  3. When the pose of the entity changes before the end of the clip, the clip stops
     (MWARD-CLIP-001, item 3).
- **Postconditions:**
  1. A new warden that emerges is under the ground in its first frame.
  2. A player who comes near in the middle of the state sees the clip from its start. When the
     server ends the state, an `emerge` clip stops and the warden stands at once.
  3. In the same case, a `dig` clip stops because the client removes the warden.

Provenance: `source_suggested` for 2 and 3; `design` for 1. Kind: semantic. Confidence: medium.

---

## 4. Inputs

### MWARD-IN-001: The values that the client gives to the files of the warden

- **Inputs:** the client state of the warden.
- **Behavior:** the files of the warden read these values and write none of them. `molang-queries.md`
  states each rule in full.

| Name | Value | Unit | Client source | Rate class | Default |
|------|-------|------|---------------|------------|---------|
| `query.is_emerging` | the pose of the entity is `emerging` | 0 or 1 | MOLQ-STATE-003 | `entity_tick` | `0.0` |
| `query.is_digging` | the pose of the entity is `digging` | 0 or 1 | MOLQ-STATE-003 | `entity_tick` | `0.0` |
| `query.is_sniffing` | the pose of the entity is `sniffing` | 0 or 1 | MOLQ-STATE-003 | `entity_tick` | `0.0` |
| `query.is_roaring` | the pose of the entity is `roaring` | 0 or 1 | MOLQ-STATE-003 | `entity_tick` | `0.0` |
| `query.is_sonic_boom` | `1.0` for 60 ticks after the event 62 | 0 or 1 | MOLQ-STATE-004 | `entity_tick` | `0.0` |
| `query.time_since_last_vibration_detection` | the time since the last event 61 | seconds | MOLQ-STATE-004 | `entity_frame` | `-1.0` |
| `variable.attack_time` | the part of the arm swing that has gone | 1 | MOLQ-VAR-002, the swing packet | `entity_frame` | `0.0` |
| `query.modified_move_speed` | the walk speed, at most 1 | walk units per tick | MOLQ-WALK-001 | `entity_frame` | `0.0` |
| `query.modified_distance_moved` | the walk position | walk units | MOLQ-WALK-001 | `entity_frame` | `0.0` |
| `query.life_time` | the entity clock | seconds | MOLQ-TIME-001 | `entity_frame` | `0.0` |
| `query.target_x_rotation` | the head pitch | degrees | MOLQ-ROT-001 | `entity_frame` | `0.0` |
| `query.target_y_rotation` | the head yaw relative to the body | degrees | MOLQ-ROT-001 | `entity_frame` | `0.0` |
| `query.swim_amount` | the swim amount of a player | 1 | MOLQ-STATE-005 | `entity_frame` | `0.0` |

  1. The value `-1.0` of `query.time_since_last_vibration_detection` means "never". A value of `0.0`
     means "now", and it must not occur without an event 61. The files show the tendrils in motion
     for each value from `0.0` to `0.5`.
  2. `query.swim_amount` of a warden is always `0.0`. The clip `swimming` thus never plays.
  3. Only parts that the client does not draw or does not evaluate read these queries:

| Name | Reader | Value |
|------|--------|-------|
| `query.hurt_time` | the heart layer | MOLQ-STATE-001 |
| `query.heartbeat_phase` | `variable.heart_alpha`, which only the heart layer reads | missing, reads as `0.0` (MOLQ-KNOWN-001) |
| `query.surface_particle_color`, `query.surface_particle_texture_coordinate`, `query.surface_particle_texture_size` | `pre_effect_script` | missing (MOLQ-KNOWN-001) |

  4. The walk accumulator of the warden has the default target `min(4 · d, 1)` of
     `client-entities.md`, CENTS-WALK-001.
  5. The files read no other value that they do not write.
- **Postconditions:**
  1. The tendrils shake for 0.5 s after each vibration. The motion becomes smaller in that time.
  2. A warden with no event and no swing packet stands, walks and looks. Its tendrils do not move,
     and no state clip plays from an event.
  3. The walk clip has its full weight at a walk speed of `1/6`. A warden has that speed when it moves
     `1/24` blocks in each tick.

Provenance: `documentation` for the names, for the constants and for `-1.0`; `source_suggested` for
the events and the durations; `design` for the other sources. Kind: semantic. Confidence: medium.

---

## 5. Layers

### MWARD-LAYER-001: The layers of the warden

- **Inputs:** the list `render_controllers` of the client entity.
- **Behavior:**
  1. The file lists these render controllers, in this order:

| Render controller | Object `color` | Drawn |
|-------------------|----------------|-------|
| `controller.render.warden` | none | yes |
| `controller.render.warden_bioluminescent_layer` | alpha `0.7` | no |
| `controller.render.warden_spots_1` | alpha from an expression | no |
| `controller.render.warden_spots_2` | alpha from an expression | no |
| `controller.render.warden_tendrils` | alpha from an expression | no |
| `controller.render.warden_heart` | alpha from an expression | no |

  2. The material of each glow layer is `warden_bioluminescent_layer`. Its render type is cutout
     (`client-entity-definition.md`, CENT-MAT-001). CENT-RC-008, item 1, thus applies to each glow
     layer.
  3. The client logs one line for each of the five glow layers (CENT-RC-008, item 3).
- **Postconditions:** the warden shows its main texture with the light of its place. No glow texture
  covers it.

Provenance: `documentation` for 1; `design` for 2 and 3. Kind: semantic. Confidence: high.

---

## 6. Constants

### MWARD-CONST-001: Constants of the warden

| Constant | Value | Specification that uses it |
|----------|-------|----------------------------|
| width | `0.9` blocks | `client-entity-render.md` (culling box) |
| height | `2.9` blocks | `client-entity-render.md` (culling box, upside-down offset) |
| eye height | `2.4650002` blocks | `client-entities.md` (eye position), `client-entity-render.md` (light) |
| height in the poses `emerging` and `digging` | `1` block, fixed | `client-entities.md`, CENTS-RIDE-009 |
| eye height in the poses `emerging` and `digging` | `0.85` blocks, fixed | the same as the eye height |
| extra culling box | MWARD-CONST-002 | `client-entity-render.md`, CEREN-VIS-002 |
| update interval | `3` ticks | `client-entities.md` |
| fire immune | yes | `client-entities.md` |
| moves in all directions in the air | no | `client-entities.md` (walk accumulator) |
| head limit `L` | `75` degrees | `client-entities.md` (body yaw) |
| death flip angle `F` | `90` degrees | `client-entity-render.md` |
| shadow radius | `0.9` blocks | `client-entity-render.md` |
| shadow strength | `1.0` | `client-entity-render.md` |
| white flash progress | `0` | `client-entity-render.md` |
| hurt colour | the red overlay | `client-entity-render.md`, CEREN-SURF-004 |
| base scale | `1` | `client-entity-definition.md`, CENT-SCR-004 |
| render type | cutout, no face culling | `client-entity-render.md` |

Provenance: `black_box_confirmed` for the width, the height, the eye height, the update interval and
the fire immunity (the type artefact); `documentation` for the base scale
(`behavior_pack/entities/warden.json` has no component `minecraft:scale`); `source_suggested` for the
other values. Kind: semantic. Confidence: medium.

### MWARD-CONST-002: The extra culling box

- **Inputs:** the pose of the entity.
- **Behavior:**
  1. In the poses `emerging` and `digging`, the warden has an extra culling box (CEREN-VIS-002,
     item 4). It goes from −3.25 to 3.25 blocks on X and Z, and from −4.5 to 5 blocks on Y.
  2. In each other pose, the warden has no extra culling box. The visible bounds of
     `geometry.warden` apply: from −2 to 2 blocks on X and Z, and from −0.5 to 5 blocks on Y.
- **Postconditions:**
  1. The client does not hide a warden that emerges or digs while one of its parts is in the view.
     This includes an arm that reaches out of the ground, and a part under a thin floor.
  2. In a roar, a hit or a sonic boom, an arm can reach 0.6 blocks out of the visible bounds. The
     culling can hide that arm when the rest of the warden is out of the view.

Provenance: `documentation` for the visible bounds and for the reach of the bones in the clips;
`design` for the extra culling box. Kind: semantic. Confidence: medium.

---

## 7. Intentional deviations

### MWARD-DEV-001: The warden does not glow

- **Rule:** MWARD-LAYER-001.
- **Reference:** Bedrock and the Java client draw five more layers with full light: the glow, two
  sets of spots that pulse, the tendrils and the heart.
- **Reason:** each of these layers needs a blend by alpha. A layer without that blend would cover the
  warden.
- **Visible to the client:** yes. A warden in the dark is dark. Its heart does not show its anger.
- **Bug reference:** none.
- **Test:** a differential test does not compare the colour of a texel that a glow layer covers.

### MWARD-DEV-002: The warden moves as in Bedrock

- **Rule:** MWARD-GEO-001, item 4, and MWARD-CLIP-001.
- **Reference:** in the Java client, the sniff has another clip length, and a hit with the arms stops
  the roar. The clip of a hit does not depend on the arm swing.
- **Reason:** the client uses the original Bedrock files, and one source gives the shape and the
  motion.
- **Visible to the client:** yes. The last 0.03 s of the clip of a hit does not show.
- **Bug reference:** none.
- **Test:** a differential test does not compare the pose of a warden with the Java client.

### MWARD-DEV-003: No particles from the ground

- **Rule:** MWARD-GEO-003.
- **Reference:** in Bedrock and in the Java client, a warden that digs or emerges throws particles
  of the block under it.
- **Reason:** the client plays no effect of an entity file (`entity-animation.md`, EANIM-FX-001).
- **Visible to the client:** yes. The ground around the warden shows no particles.
- **Bug reference:** none.
- **Test:** none.

---

## 8. Unresolved

1. The public sources do not state how long `query.is_sonic_boom` is `1.0` in Bedrock. The client uses
   60 ticks. This is the component `minecraft:behavior.sonic_boom` of the Bedrock behaviour pack
   (3 s), and the length of the clip.
2. The public sources do not state how `query.modified_move_speed` follows the speed of the warden.
   The client uses the factor 4 of each entity type, as `mob-frog.md`, section 7, states.
