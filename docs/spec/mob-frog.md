# The frog of the client: behavioural specification

Version: see `assets/minecraft/version.json`.

Entity type: `minecraft:frog`.

This document states what the client draws for a frog. The client draws it from the original,
unmodified files of the Bedrock pack (`entity-geometry.md`, EGEO-PACK-004). Those files state the
geometry, the clips, the controllers and the visible bones. This document names the files and
states each value that the client gives to them.

## 0. Conventions

### 0.1 Terms

- **Bedrock pack**, **file space**, **bone**, **content error**: as `entity-geometry.md`,
  section 0.1, defines them.
- **Clip**, **controller**: as `entity-animation.md`, section 0.1, defines them.
- **Client entity**, **render controller**, **short name**: as `client-entity-definition.md`,
  section 0.1, defines them.
- **Type artefact**: as `mob-pig.md`, section 0.1, defines it.
- **Pose of the entity**: the value of `query.pose` (`molang-queries.md`, MOLQ-STATE-001).
  This is the pose in the entity data, not the pose of the bones.
- **Variant entry**: an entry of the registry `minecraft:frog_variant`.
- **Built-in entry**: a variant entry of the table in MFROG-VAR-001 with the `asset_id` of that
  table.

### 0.2 Provenance and confidence

The labels of `registry.md`, section 0.3, apply. The kinds of rule are those of `README.md`,
section "Semantics, not accidents". The label `design` of `entity-geometry.md`, section 0.2,
applies. The label `documentation` refers to the files of the Bedrock pack and to the public
Bedrock documentation.

### 0.3 ID prefixes

| Prefix | Subject |
|--------|---------|
| `MFROG-DATA` | the entity data of the frog |
| `MFROG-GEO` | the files of the frog |
| `MFROG-VAR` | variants and textures |
| `MFROG-IN` | the values that the client gives to the files |
| `MFROG-CONST` | constants of the frog that other specifications use |
| `MFROG-DEV` | intentional deviations |

### 0.4 Scope

In scope: the files of the frog, the variants, the inputs of the files and the per-type constants.

Out of scope: the tadpole (another entity type), sounds and particles. The client draws no line to
the tongue target, and the tongue has the length that its clip gives. The placement transform,
the hurt colour, the death rotation, the light and the shadow shape are in
`client-entity-render.md`.

---

## 1. Entity data

### MFROG-DATA-001: Indices of the frog

- **Inputs:** the entity data of a frog (`client-entities.md`, CENTS-DATA-001).
- **Behavior:** the indices 0 to 17 are those of `client-entities.md`, CENTS-DATA-002. The frog
  also has these indices:

| Index | Wire type | Default | Meaning | Read by the client |
|-------|-----------|---------|---------|--------------------|
| 18 | `FrogVariant` (type id 27) | the id of `minecraft:temperate` | variant | yes |
| 19 | `OptionalUnsignedInt` (type id 19) | absent | network id of the tongue target | no (no visible effect) |

  1. A value of index 18 is the numeric id of an entry of the registry
     `minecraft:frog_variant`, with the rules of `mob-pig.md`, MPIG-DATA-001, items 1 to 3.
  2. The variant queries of `molang-queries.md`, MOLQ-STATE-001 and MOLQ-STATE-002, read the entry
     of index 18.
  3. The pose of the entity is index 6 (`client-entities.md`, CENTS-DATA-002).
- **Postconditions:** a frog with no value at index 18 is a temperate frog.

Provenance: `black_box_confirmed` for the indices and the wire types
(`crates/render/model/mcrs_minecraft_block_model/tests/fixtures/vanilla/entity_types.json`, the type
`minecraft:frog`); `source_suggested` for the defaults. Kind: wire for the indices and the
types; semantic for the defaults. Confidence: medium.

---

## 2. Files

### MFROG-GEO-001: The files of the frog

- **Inputs:** the Bedrock pack.
- **Behavior:**
  1. The client entity is `minecraft:frog` of the file `entity/frog.entity.json`. The client uses
     this file, and each file that it refers to, with no edit.
  2. The file refers to these definitions:

| Kind | Identifier |
|------|------------|
| geometry | `geometry.frog` |
| clips | the clips `animation.frog.*` that the map `animations` names, and `animation.common.look_at_target`, which no controller plays |
| controllers | the controllers `controller.animation.frog.*` that the map `animations` names |
| render controller | `controller.render.frog` |
| images | `textures/entity/frog/temperate_frog`, `cold_frog` and `warm_frog` |

  3. The geometry is `geometry.frog` for each variant. A frog has no baby form.
  4. The files decide which clip plays, how clips blend, how long a clip is and which bone is
     visible. No rule of this document adds a clip, a condition or a hidden bone.
- **Postconditions:** the frog has the shape and the motion of the frog of Bedrock.

Provenance: `documentation` for 2; `design` for 1, 3 and 4. Kind: semantic. Confidence: high.

---

## 3. Variants

### MFROG-VAR-001: The variant entries

- **Inputs:** the variant entry that the entity data of the frog gives (MFROG-DATA-001).
- **Behavior:**
  1. A variant entry has the field `asset_id`. Its image is that of `mob-pig.md`, MPIG-VAR-001,
     item 2.
  2. The game has these entries:

| Entry | `asset_id` |
|-------|------------|
| `minecraft:temperate` | `minecraft:entity/frog/frog_temperate` |
| `minecraft:warm` | `minecraft:entity/frog/frog_warm` |
| `minecraft:cold` | `minecraft:entity/frog/frog_cold` |

- **Postconditions:** none.

Provenance: `black_box_confirmed` (the client jar, `data/minecraft/frog_variant/`, and
`assets/minecraft/textures/entity/frog/`). Kind: semantic. Confidence: high.

### MFROG-VAR-002: The variant number and the texture

- **Inputs:** the variant entry of the frog.
- **Behavior:**
  1. `query.variant` of a built-in entry is the number of this table. The file then selects the
     image:

| Built-in entry | `query.variant` | Image of the Bedrock pack |
|----------------|-----------------|---------------------------|
| `minecraft:temperate` | 0 | `textures/entity/frog/temperate_frog` |
| `minecraft:cold` | 1 | `textures/entity/frog/cold_frog` |
| `minecraft:warm` | 2 | `textures/entity/frog/warm_frog` |

  2. For each other entry, `query.variant` is 0. The client replaces the texture `temperate` of the
     entity with the image of `asset_id` (`client-entity-definition.md`, CENT-SEL-003).
  3. When the registry of the client has no entry with the id of the entity data, `query.variant` is
     0. The client replaces the texture `temperate` with the missing texture of the resource pack.
     The client uses the same texture for an entry whose image does not exist.
  4. When a later update of the entity data gives another entry, the next frame uses the texture of
     that entry.
- **Postconditions:** the player sees each frog. An entry with the id `minecraft:cold` and another
  `asset_id` is not a built-in entry, so it shows the image of the data pack.

Provenance: `documentation` for the numbers (`Mojang/bedrock-samples`,
`behavior_pack/entities/frog.json`: the component `minecraft:variant` of each component group; and the
array of `controller.render.frog`); `design` for 2 to 4. Kind: semantic. Confidence: high.

---

## 4. Inputs

### MFROG-IN-001: The values that the client gives to the files of the frog

- **Inputs:** the client state of the frog.
- **Behavior:** the files of the frog read these values. `molang-queries.md` states each rule in
  full. A value that is not in the table has no reader in these files.

| Name | Value | Unit | Client source | Rate class | Default |
|------|-------|------|---------------|------------|---------|
| `query.modified_move_speed` | the walk speed, at most 1 | walk units per tick | CENTS-WALK-002 | `entity_frame` | `0.0` |
| `query.ground_speed` | the horizontal speed | blocks per second | MOLQ-MOVE-001 | `entity_tick` | `0.0` |
| `query.vertical_speed` | the vertical speed | blocks per second | MOLQ-MOVE-001 | `entity_tick` | `0.0` |
| `query.is_in_water` | the in-water flag | 0 or 1 | CENTS-FLAG-002 | `entity_tick` | `0.0` |
| `query.is_jump_goal_jumping` | the pose of the entity is `long_jumping` | 0 or 1 | MOLQ-STATE-003 | `entity_tick` | `0.0` |
| `query.is_croaking` | the pose of the entity is `croaking` | 0 or 1 | MOLQ-STATE-003 | `entity_tick` | `0.0` |
| `query.is_eating_mob` | the pose of the entity is `using_tongue` | 0 or 1 | MOLQ-STATE-003 | `entity_tick` | `0.0` |
| `query.variant` | the number of MFROG-VAR-002 | 1 | MFROG-DATA-001 | `entity_tick` | `0.0` |

  1. The walk accumulator of the frog has the default target `min(4 · d, 1)` of
     `client-entities.md`, CENTS-WALK-001. The frog gives no other target, also not while it jumps.
  2. The files read no `variable.` that the files do not write. The client gives the frog no value
     that only the frog has.
- **Postconditions:** the constants of the files have these effects in blocks:
  1. The walk clip and the swim clip have their full weight at a walk speed of `0.1`. A frog has that
     speed when it moves 0.025 blocks in each tick (0.5 blocks per second).
  2. In water, the frog changes between the idle clip and the swim clip at a walk speed of `0.15`.
     That is 0.0375 blocks in each tick (0.75 blocks per second).
  3. The time of each clip of the frog is real time. It does not follow the distance.

Provenance: `documentation` for the names and the constants (the files of MFROG-GEO-001); `design` for
the sources. Kind: semantic. Confidence: medium (section 7).

---

## 5. Constants

### MFROG-CONST-001: Constants of the frog

| Constant | Value | Specification that uses it |
|----------|-------|----------------------------|
| width | `0.5` blocks | `client-entity-render.md` (culling box) |
| height | `0.5` blocks | `client-entity-render.md` (culling box, upside-down offset) |
| eye height | `0.425` blocks | `client-entities.md` (eye position), `client-entity-render.md` (light) |
| update interval | `3` ticks | `client-entities.md` |
| fire immune | no | `client-entities.md` |
| moves in all directions in the air | no | `client-entities.md` (walk accumulator) |
| head limit `L` | GOAL-CTL-011 of `mob-goals.md` | `client-entities.md` (body yaw) |
| death flip angle `F` | `90` degrees | `client-entity-render.md` |
| shadow radius | `0.3` blocks | `client-entity-render.md` |
| shadow strength | `1.0` | `client-entity-render.md` |
| white flash progress | `0` | `client-entity-render.md` |
| base scale | `1` | `client-entity-definition.md`, CENT-SCR-004 |
| render type | cutout, no face culling | `client-entity-render.md` |

Provenance: `black_box_confirmed` for the width, the height, the eye height, the update
interval and the fire immunity (`crates/render/model/mcrs_minecraft_block_model/tests/fixtures/vanilla/entity_types.json`,
the type `minecraft:frog`); `documentation` for the base scale (`behavior_pack/entities/frog.json`
has no component `minecraft:scale`); `source_suggested` for the other values. Kind: semantic.
Confidence: medium.

---

## 6. Intentional deviations

### MFROG-DEV-001: The frog moves as in Bedrock

- **Rule:** MFROG-GEO-001, item 4, and MFROG-IN-001.
- **Reference:** the Java client has other clips and other conditions:
  - the walk clip and the swim clip follow the distance, not the real time;
  - the walk and the jump add. In Bedrock, a frog that jumps has no walk clip;
  - the jump clip is 0.5 s long, not 0.375 s;
  - the idle clip in water plays only when the frog does not move;
  - the walk speed grows with the factor 25, not 4.
- **Reason:** the client uses the original Bedrock files, and one source gives the shape and the
  motion.
- **Visible to the client:** yes. The legs of a frog move with another rhythm than in the Java
  client.
- **Bug reference:** none.
- **Test:** a differential test does not compare the pose of a frog with the Java client.

### MFROG-DEV-002: The image of a built-in variant

- **Rule:** MFROG-VAR-002, item 1.
- **Reference:** the Java client draws the image of `asset_id` for each entry. A resource pack can
  replace it.
- **Reason:** the image of the Bedrock pack belongs to the geometry of the Bedrock pack.
- **Visible to the client:** yes, only with a resource pack that replaces the image of a built-in
  entry. The frog then keeps the image of the Bedrock pack.
- **Bug reference:** none.
- **Test:** none.

---

## 7. Unresolved

1. The public sources do not state how Bedrock computes `query.modified_move_speed`. The client uses
   the walk speed of `client-entities.md`, CENTS-WALK-001, with the factor 4 for each entity type
   (`molang-queries.md`, MOLQ-WALK-001, postcondition 3). When a sample of Bedrock shows another
   factor for the frog, only MFROG-IN-001, item 1, changes.
