# The pig of the client: behavioural specification

Version: see `assets/minecraft/version.json`.

Entity type: `minecraft:pig`.

This document states what the client draws for a pig. The client draws it from the original,
unmodified files of the Bedrock pack (`entity-geometry.md`, EGEO-PACK-004). Those files state the
geometries, the clips, the textures and the saddle layer. This document names the files and states
each value that the client gives to them.

## 0. Conventions

### 0.1 Terms

- **Bedrock pack**, **file space**, **model unit**, **geometry**, **bone**, **cube**, **content
  error**: as `entity-geometry.md`, section 0.1, defines them.
- **Clip**: as `entity-animation.md`, section 0.1, defines it.
- **Client entity**, **render controller**, **layer**, **short name**: as
  `client-entity-definition.md`, section 0.1, defines them.
- **Type artefact**: the file `crates/render/model/mcrs_minecraft_block_model/tests/fixtures/vanilla/entity_types.json`.
  The task `dumpEntityTypes` of `tools/vanilla-oracle` writes it. For each entity type, it gives the
  size, the eye height, the update interval, the fire immunity and the entity data indices with
  their wire types.
- **Variant entry**: an entry of the registry `minecraft:pig_variant`.
- **Built-in entry**: a variant entry of the table in MPIG-VAR-001 with the `asset_id` and the
  `baby_asset_id` of that table.
- **Climate**: the value of the entity property `minecraft:climate_variant` (MPIG-VAR-002).

### 0.2 Provenance and confidence

The labels of `registry.md`, section 0.3, apply. The kinds of rule are those of `README.md`,
section "Semantics, not accidents". The label `design` of `entity-geometry.md`, section 0.2,
applies. The label `documentation` refers to the files of `Mojang/bedrock-samples` and to the public
Bedrock documentation.

### 0.3 ID prefixes

| Prefix | Subject |
|--------|---------|
| `MPIG-DATA` | the entity data of the pig |
| `MPIG-GEO` | the files of the pig and the size of a baby |
| `MPIG-VAR` | variants and textures |
| `MPIG-IN` | the values that the client gives to the files |
| `MPIG-LAYER` | the saddle layer |
| `MPIG-CONST` | constants of the pig that other specifications use |
| `MPIG-DEV` | intentional deviations |

### 0.4 Scope

In scope: the files of the pig, the variants, the inputs of the files, the saddle layer and the
per-type constants.

Out of scope: the client state of an entity (`client-entities.md`), the placement transform,
the hurt colour, the death rotation, the light, the shadow shape and the name tag
(`client-entity-render.md`). Sounds and particles are out of scope. A pig that a player rides
is out of scope, except where `client-entities.md` states it.

---

## 1. Entity data

### MPIG-DATA-001: Indices of the pig

- **Inputs:** the entity data of a pig (`client-entities.md`, CENTS-DATA-001).
- **Behavior:** the indices 0 to 17 are those of `client-entities.md`, CENTS-DATA-002. The pig
  also has these indices:

| Index | Wire type | Default | Meaning | Read by the client |
|-------|-----------|---------|---------|--------------------|
| 18 | `VarInt` (type id 1) | 0 | boost length in ticks, 0 when the pig does not boost (ANIM-RIDE-003) | no |
| 19 | `PigVariant` (type id 28) | the id of `minecraft:temperate` | variant | yes |
| 20 | `PigSoundVariant` (type id 29) | the id of `minecraft:classic` | sound variant | no |

  1. A value of index 19 is the numeric id of an entry of the registry `minecraft:pig_variant`.
     The numeric id is the position of the entry in the registry data that the server sent,
     from 0.
  2. The default is the id of `minecraft:temperate` when the synced registry has that entry.
     Otherwise, it is the id of one entry of the registry. Which entry is unspecified.
  3. The server does not send an index that has its default value. The default of index 19
     therefore selects the texture of most pigs that the server adds.
  4. The variant queries of `molang-queries.md`, MOLQ-STATE-001 and MOLQ-STATE-002, read the entry
     of index 19.
- **Postconditions:** a pig with no value at index 19 is a temperate pig.

Provenance: `black_box_confirmed` for the indices and the wire types
(`crates/render/model/mcrs_minecraft_block_model/tests/fixtures/vanilla/entity_types.json`, the type
`minecraft:pig`; the type ids are those of the entity data codec of
`crates/data/protocol/mcrs_minecraft_protocol_game/src/entity.rs`); `source_suggested` for the defaults and
item 3. Kind: wire for the indices and the types; semantic for the defaults. Confidence:
medium.

---

## 2. Files

### MPIG-GEO-001: The files of the pig

- **Inputs:** the Bedrock pack.
- **Behavior:**
  1. The client entity is `minecraft:pig` of the file `entity/pig.entity.json`. The client uses this
     file, and each file that it refers to, with no edit.
  2. The Bedrock pack has a second client entity `minecraft:pig` with a lower `min_engine_version`.
     `client-entity-definition.md`, CENT-FILE-002, item 1, removes it.
  3. The file refers to these definitions:

| Kind | Identifier |
|------|------------|
| geometry of an adult | `geometry.pig.v3`, 64 × 64 |
| geometry of a baby | `geometry.pig.baby`, 32 × 32 |
| clips | `animation.pig.setup`, `animation.quadruped.walk` and `animation.common.look_at_target`; also `animation.pig.baby_transform`, which nothing plays |
| render controllers | `controller.render.saddle`, then `controller.render.pig.v4` |
| images | `textures/entity/pig/` and `textures/entity/saddle_v2` |

  4. The files decide which clip plays, how a leg swings and which geometry a baby has. No rule of
     this document adds a clip or a condition.
- **Postconditions:** the pig has the shape and the motion of the pig of Bedrock. An adult has one
  geometry for each climate.

Provenance: `documentation` for 2 and 3; `design` for 1 and 4. Kind: semantic. Confidence: high.

### MPIG-GEO-002: The size of a baby

- **Inputs:** `query.is_baby`.
- **Behavior:**
  1. The base scale (`client-entity-definition.md`, CENT-SCR-004, item 5) of a baby pig is `0.5`. The
     base scale of an adult is `1`.
  2. The scale expression of the file gives `2.0` for a baby and `1.0` for an adult. The product with
     the base scale is `1` for each pig.
  3. No other rule changes the size of a baby. The scale attribute stays a separate factor.
- **Postconditions:** a baby pig has the size of its geometry. Its body is 7 model units wide and
  9 model units long, as the body of the baby pig of the Java client.

Provenance: `documentation` (`Mojang/bedrock-samples`, `behavior_pack/entities/pig.json`: the component
group of a baby has `minecraft:scale` with the value `0.5`; `entity/pig.entity.json` for the
expression); `design` for the product. The cube sizes of `geometry.pig.baby` are the sizes of the
baby pig in
`crates/render/model/mcrs_minecraft_block_model/tests/fixtures/vanilla/entity_models.json`. Thus a baby
with the scale `2.0` alone is two times too large. Kind: semantic. Confidence: high.

---

## 3. Variants

### MPIG-VAR-001: The variant data

- **Inputs:** the variant entry of the pig. Index 19 of the entity data gives it
  (MPIG-DATA-001). The registry `minecraft:pig_variant` comes from the server with the
  other synced registries.
- **Behavior:**
  1. A variant entry has the fields `asset_id`, `baby_asset_id` and `model`. `model` is
     `normal` or `cold`. When `model` is absent, it is `normal`.
  2. The texture of an asset id `ns:path` is the file `assets/ns/textures/path.png`.
  3. The built-in entries are:

| Entry | `asset_id` | `baby_asset_id` | `model` |
|-------|------------|-----------------|---------|
| `minecraft:temperate` | `minecraft:entity/pig/pig_temperate` | `minecraft:entity/pig/pig_temperate_baby` | `normal` |
| `minecraft:warm` | `minecraft:entity/pig/pig_warm` | `minecraft:entity/pig/pig_warm_baby` | `normal` |
| `minecraft:cold` | `minecraft:entity/pig/pig_cold` | `minecraft:entity/pig/pig_cold_baby` | `cold` |

- **Postconditions:** none.

Provenance: `black_box_confirmed` (the client jar, `data/minecraft/pig_variant/temperate.json`,
`warm.json` and `cold.json`; the textures under `assets/minecraft/textures/entity/pig/`). Kind:
semantic. Confidence: high.

### MPIG-VAR-002: The climate and the texture

- **Inputs:** the variant entry of the pig and `query.is_baby`.
- **Behavior:**
  1. The host declares the entity property `minecraft:climate_variant` (`molang-queries.md`,
     MOLQ-PROP-001). Its type is `enum` with the values `'temperate'`, `'warm'` and `'cold'`.
  2. For each pig, the host sets the property when it adds the pig, and again when the variant entry
     changes. The value is the climate of this table. The file then selects the image:

| Variant entry | Climate | Short name, adult | Short name, baby |
|---------------|---------|-------------------|------------------|
| built-in `minecraft:temperate` | `'temperate'` | `default` | `baby_default` |
| built-in `minecraft:warm` | `'warm'` | `warm` | `baby_warm` |
| built-in `minecraft:cold` | `'cold'` | `cold` | `baby_cold` |
| each other entry | `'temperate'` | `default` | `baby_default` |

  3. For an entry that is not built in, the host replaces two textures of the entity
     (`client-entity-definition.md`, CENT-SEL-003). The image of `asset_id` replaces `default`. The
     image of `baby_asset_id` replaces `baby_default`.
  4. The client does not read the field `model` of the entry. Each adult has the geometry
     `geometry.pig.v3`, and each baby has the geometry `geometry.pig.baby`.
  5. The host never replaces the texture `saddle`.
- **Postconditions:** a data pack that adds a pig variant needs no change to a file of the Bedrock pack.
  An image for the model `cold` also fits, because `geometry.pig.v3` has the second body cube of that
  model at the same place of the image.

Provenance: `documentation` for the property, its values and its default (`Mojang/bedrock-samples`,
`behavior_pack/entities/pig.json`) and for the short names (`entity/pig.entity.json`,
`controller.render.pig.v4`); `design` for 3 to 5. Kind: semantic. Confidence: high.

### MPIG-VAR-003: A variant that the client does not know

- **Inputs:** a pig with a variant id that is not in the registry of the client, or a variant
  entry with an asset that has no image.
- **Behavior:**
  1. The client draws the body layer of the pig. It always draws this layer.
  2. The climate is `'temperate'`. The missing texture of the resource pack replaces the texture
     `default` or `baby_default`, or only the one whose image does not exist.
  3. When a later update of the entity data gives a known variant, the client uses the
     texture of that variant from the next frame.
- **Postconditions:** the player sees each pig, also with a variant that the client does not
  know.

Provenance: `design` (the reference cannot receive an unknown id). Kind: semantic. Confidence:
medium.

---

## 4. Inputs

### MPIG-IN-001: The values that the client gives to the files of the pig

- **Inputs:** the client state of the pig.
- **Behavior:** the files of the pig read these values. `molang-queries.md` states each rule in full. A
  value that is not in the table has no reader in these files.

| Name | Value | Unit | Client source | Rate class | Default |
|------|-------|------|---------------|------------|---------|
| `query.modified_distance_moved` | the walk position; for a baby, with the factor 3 | walk units | CENTS-WALK-002 | `entity_frame` | `0.0` |
| `query.modified_move_speed` | the walk speed, at most 1 | walk units per tick | CENTS-WALK-002 | `entity_frame` | `0.0` |
| `query.target_x_rotation` | the pitch of the head | degrees | CENTS-FRAME-001 | `entity_frame` | `0.0` |
| `query.target_y_rotation` | the head yaw less the body yaw | degrees | CENTS-FRAME-001 | `entity_frame` | `0.0` |
| `query.is_baby` | the baby flag | 0 or 1 | MOLQ-STATE-001 | `entity_tick` | `0.0` |
| `query.is_saddled` | MPIG-LAYER-001 | 0 or 1 | MOLQ-STATE-001 | `entity_tick` | `0.0` |
| `query.property('minecraft:climate_variant')` | the climate | string | MPIG-VAR-002 | `entity_tick` | `'temperate'`, because the host sets it for each pig |

  1. The walk accumulator of the pig has the default target of `client-entities.md`, CENTS-WALK-001.
  2. The files read no `variable.` that the files do not write.
- **Postconditions:** a leg swings by at most 80 degrees at a walk speed of 1. A pig that stands still
  has straight legs. The snout of a pig with a positive pitch points down.

Provenance: `documentation` for the names and the constants (the files of MPIG-GEO-001);
`design` for the sources. Kind: semantic. Confidence: high.

---

## 5. The saddle layer

### MPIG-LAYER-001: The saddle

- **Inputs:** the item in the saddle equipment slot of the pig (`client-entities.md`), and
  `query.is_baby`.
- **Behavior:**
  1. `query.is_saddled` is `1.0` when the saddle slot holds an item and the pig is not a baby
     (`molang-queries.md`, MOLQ-STATE-001, item 7).
  2. The render controller `controller.render.saddle` reads this query. It draws the bone `body` of the
     adult geometry with the texture `saddle`, and hides each other bone. The value 0 hides each bone.
  3. The texture is `textures/entity/saddle_v2` of the Bedrock pack for each item. The client does not
     read the equipment asset of the item.
  4. The saddle shows over the body: the render controller of the saddle is before that of the body
     (`client-entity-definition.md`, CENT-RC-001, item 3).
  5. The layer uses the hurt colour of the body layer (`client-entity-render.md`).
- **Postconditions:** the saddle moves with the body. A pig in the climate `'cold'` shows the saddle over
  its fur. A baby shows no saddle, also when the server sends one.

Provenance: `documentation` for 2 (the render controller); `design` for the source of the query and for
3 and 4. The render controller has no test for a baby, and the behaviour pack of Bedrock gives a saddle
only to an adult. Kind: semantic. Confidence: medium.

---

## 6. Constants

### MPIG-CONST-001: Constants of the pig

| Constant | Value | Specification that uses it |
|----------|-------|----------------------------|
| width | `0.9` blocks | `client-entity-render.md` (culling box) |
| height | `0.9` blocks | `client-entity-render.md` (culling box, upside-down offset) |
| eye height | `0.765` blocks | `client-entities.md` (eye position), `client-entity-render.md` (light) |
| size of a baby | the adult values × `0.5` | the same |
| update interval | `3` ticks | `client-entities.md` |
| fire immune | no | `client-entities.md` |
| moves in all directions in the air | no | `client-entities.md` (walk accumulator) |
| head limit `L` | GOAL-CTL-011 of `mob-goals.md` | `client-entities.md` (body yaw) |
| death flip angle `F` | `90` degrees | `client-entity-render.md` |
| shadow radius | `0.7` blocks | `client-entity-render.md` |
| shadow strength | `1.0` | `client-entity-render.md` |
| white flash progress | `0` | `client-entity-render.md` |
| base scale | `1` for an adult, `0.5` for a baby (MPIG-GEO-002) | `client-entity-definition.md`, CENT-SCR-004 |
| render type of each layer | cutout, no face culling | `client-entity-render.md` |

Provenance: `black_box_confirmed` for the width, the height, the eye height, the update
interval and the fire immunity (`crates/render/model/mcrs_minecraft_block_model/tests/fixtures/vanilla/entity_types.json`,
the type `minecraft:pig`); `documentation` for the base scale; `source_suggested` for the other
values. Kind: semantic. Confidence: medium.

---

## 7. Intentional deviations

### MPIG-DEV-001: The pig looks and moves as in Bedrock

- **Rule:** MPIG-GEO-001, MPIG-VAR-002 and MPIG-LAYER-001.
- **Reference:** the Java client differs in these points:
  - a leg swings by 80.21 degrees, not by 80;
  - an adult of the climate `cold` has its own geometry, and the other adults have no second body cube;
  - the saddle is a copy of the full model, one half model unit larger, and its image comes from the
    equipment asset of the item;
  - the head pivot of an adult is one model unit nearer to the body.
- **Reason:** the client uses the original Bedrock files, and one source gives the shape and the motion.
- **Visible to the client:** yes, but hardly. A resource pack that replaces the image of a built-in
  variant or of the saddle has no effect on the pig.
- **Bug reference:** none.
- **Test:** a differential test does not compare the shape or the pose of a pig with the Java client.

---

## 8. Unresolved

1. The rules `client-entity-definition.md`, CENT-RC-001, item 3, and CENT-SCR-004, item 5, have open
   points that this document uses: the layer order at an equal depth, and the product of the two scales.
   Section 7 of that document gives the selected behaviour.
