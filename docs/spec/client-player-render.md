# Rendering of a player by the client: behavioural specification

Version: see `assets/minecraft/version.json`.

This document states how the client draws a player: the model, the skin and the pose. The model and
the pose come from the original, unmodified files of the Bedrock pack (`entity-geometry.md`,
EGEO-PACK-004). This document states each value that the client gives to those files, and each
transform that the client adds. The local player draws in the world as `client-camera.md`,
CCAM-VIEW-002, states.

The document also states the figure of the local player in the inventory screen (section 5). The
creative screen uses these rules for its figure. The rules of `client-entity-render.md` apply to a
player as to each living entity. This document gives only what is particular to a player. It does
not prescribe an architecture.

## 0. Conventions

### 0.1 Terms

- **Skin**: the texture of a player, 64 by 64 texels. Section 2 defines it.
- **Model type**: `wide` or `slim`. A slim model has arms of 3 texels, a wide model arms of 4.
- **First layer** and **second layer**: the boxes of the body parts, and the boxes around them
  that are a little larger. The second layer shows a hat, a jacket, sleeves and trousers.
- **Default skin**: the skin of the resource pack that the client draws when it has no other
  skin of the player.
- **Host**: a program that uses the client crates with no server, and that adds and moves the
  players itself.
- **Bedrock pack**, file space, internal space, model unit, box UV, bone and rest pose: as
  `entity-geometry.md` defines them.
- **Clip**: as `entity-animation.md`, section 0.1, defines it.
- **Client entity**, **render controller**, **short name**: as `client-entity-definition.md`,
  section 0.1, defines them.
- **Placement**: the transform of the full model by `client-entity-render.md`, CEREN-PLACE-002, with
  the pose rotation of `player-pose.md`, POSE-REN-001.
- **Bend**: a turn in the middle of an arm, of a leg or of the body.
- **GUI unit**, **W**, **H** and **mouse position**: as `client-widget.md`, section 0.1, defines
  them. The mouse position (`mx`, `my`) is in whole GUI units.
- **Inventory image**: the background image of the inventory screen of the local player. It is
  176 by 166 GUI units. Its top left corner is the image origin (`ix`, `iy`).
- **Figure**: the model of the local player that the client draws in a GUI rectangle. The client
  draws it on the inventory image, right of the armour slots (section 5). It also draws it in the
  survival inventory tab of the creative screen (`client-creative-inventory.md`, CCI-LAY-007).
  That rule gives another figure rectangle and another size.
- **Cursor stack**: the stack that the player carries with the mouse, as `inventory.md` uses the
  term.

### 0.2 Provenance and confidence

The labels of `registry.md`, section 0.3, apply. The kinds of rule are those of `README.md`,
section "Semantics, not accidents". The label `documentation` refers to the public documentation of
the skin layout, to the files of `Mojang/bedrock-samples` and to the public Bedrock documentation.
The label `design` of `entity-geometry.md`, section 0.2, applies. The rules of section 5 come from
the reference and have the label `source_suggested`.

### 0.3 ID prefixes

| Prefix | Subject |
|--------|---------|
| `CPR-MODEL` | the files, the boxes and the bones of the model |
| `CPR-SKIN` | the skin image and where it comes from |
| `CPR-POSE` | head, walk, crouch and the owner of each transform |
| `CPR-IN` | the values that the client gives to the files |
| `CPR-HOST` | players that a host adds |
| `CPR-FIG` | the figure in the inventory screen |
| `CPR-DEV` | intentional deviations |

### 0.4 Scope

In scope: a player that the server adds with the entity type `minecraft:player`, and a player
that a host adds. The name tag of a player is in scope (`client-entity-render.md`,
CEREN-NAME-003 and CEREN-NAME-005). Out of scope: the cape, the elytra, items in hands, armour, the
swing of an arm, the bend and the skin parts that a player hides. `player-pose.md` states the client
state of sleep, swimming, crawl, flight with elytra and the spin attack of a player. The bones of the
cape and of the items are in scope (CPR-MODEL-002). The client draws nothing on them.

The local player in the world follows these rules when it draws. It draws in third person
(`client-camera.md`, CCAM-VIEW-002).

The figure of the local player in the inventory screen is in scope (section 5). The list above
applies also to the figure, except that the figure is not in the world, so it has no name tag. It
has no cape, elytra, items in hands or armour. The slots and the other parts of the inventory
screen are out of scope.

---

## 1. Model

### CPR-MODEL-001: Files, boxes and size of the model

- **Inputs:** the model type.
- **Behavior:**
  1. The client entity is `minecraft:player` of the file `entity/player.entity.json` of the Bedrock
     pack. The client uses this file, and each file that it refers to, with no edit.
  2. The geometry is `geometry.humanoid.custom` for `wide` and `geometry.humanoid.customSlim` for
     `slim` (CPR-SKIN-006). The two geometries set no texture size, so their texture size is 64 by 64
     (`entity-geometry.md`, EGEO-UV-004, item 2).
  3. The Bedrock pack defines `geometry.humanoid.custom` two times, with equal boxes and bones. The
     selection by `entity-geometry.md`, EGEO-PACK-002, thus does not change the picture. Only the file
     `models/mobs.json` defines `geometry.humanoid.customSlim`.
  4. The geometries have these boxes, in file space, in model units:

| Part | Origin | Size | UV of the first layer | UV of the second layer |
|------|--------|------|-----------------------|------------------------|
| head | `(−4, 24, −4)` | `(8, 8, 8)` | `[0, 0]` | `[32, 0]` |
| body | `(−4, 12, −2)` | `(8, 12, 4)` | `[16, 16]` | `[16, 32]` |
| right arm, wide | `(−8, 12, −2)` | `(4, 12, 4)` | `[40, 16]` | `[40, 32]` |
| left arm, wide | `(4, 12, −2)` | `(4, 12, 4)` | `[32, 48]` | `[48, 48]` |
| right arm, slim | `(−7, 11.5, −2)` | `(3, 12, 4)` | `[40, 16]` | `[40, 32]` |
| left arm, slim | `(4, 11.5, −2)` | `(3, 12, 4)` | `[32, 48]` | `[48, 48]` |
| right leg | `(−3.9, 0, −2)` | `(4, 12, 4)` | `[0, 16]` | `[0, 32]` |
| left leg | `(−0.1, 0, −2)` | `(4, 12, 4)` | `[16, 48]` | `[0, 48]` |

  5. Each box of the second layer has the box of its part, grown by `0.5` on each side for the
     head and by `0.25` for the other parts.
  6. The scale expression of the file gives `0.9375` on each axis. The base scale of a player is `1`
     (`client-entity-definition.md`, CENT-SCR-004). The client applies no other scale, except the
     scale attribute.
- **Postconditions:** the top of the head is 1.875 blocks above the feet when the scale attribute is
  1. A slim model is 1 texel narrower at each arm, and its arms are half a model unit lower.

Provenance: `documentation` for 2 to 6 (`entity/player.entity.json`,
`models/entity/humanoid.custom.geo.json`, `models/mobs.json`); `design` for 1. Kind: semantic.
Confidence: high.

### CPR-MODEL-002: Bones of the model

- **Inputs:** the model type.
- **Behavior:**
  1. The geometries have these bones. The name of a bone is the address that a clip and a resource
     pack use. A comparison of bone names ignores the letter case (`entity-geometry.md`).
  2. A pivot is in file space, in model units. The two model types have the same pivot when the
     column "Pivot, slim" is empty.

| Bone | Parent | Pivot, wide | Pivot, slim | Boxes |
|------|--------|-------------|-------------|-------|
| `root` | none | `(0, 0, 0)` | | none |
| `waist` | `root` | `(0, 12, 0)` | | none |
| `body` | `waist` | `(0, 24, 0)` | | body, first layer |
| `jacket` | `body` | `(0, 24, 0)` | | body, second layer |
| `cape` | `body` | `(0, 24, 3)` | `(0, 24, −3)` | none |
| `head` | `body` | `(0, 24, 0)` | | head, first layer |
| `hat` | `head` | `(0, 24, 0)` | | head, second layer |
| `rightArm` | `body` | `(−5, 22, 0)` | `(−5, 21.5, 0)` | right arm, first layer |
| `rightSleeve` | `rightArm` | `(−5, 22, 0)` | `(−5, 21.5, 0)` | right arm, second layer |
| `rightItem` | `rightArm` | `(−6, 15, 1)` | `(−6, 14.5, 1)` | none |
| `leftArm` | `body` | `(5, 22, 0)` | `(5, 21.5, 0)` | left arm, first layer |
| `leftSleeve` | `leftArm` | `(5, 22, 0)` | `(5, 21.5, 0)` | left arm, second layer |
| `leftItem` | `leftArm` | `(6, 15, 1)` | `(6, 14.5, 1)` | none |
| `rightLeg` | `root` | `(−1.9, 12, 0)` | | right leg, first layer |
| `rightPants` | `rightLeg` | `(−1.9, 12, 0)` | | right leg, second layer |
| `leftLeg` | `root` | `(1.9, 12, 0)` | | left leg, first layer |
| `leftPants` | `leftLeg` | `(1.9, 12, 0)` | | left leg, second layer |

  3. No bone has a rest rotation. The bone `leftLeg` of the slim geometry has the mirror flag. No
     other bone has it.
  4. A bone with no box draws nothing. A clip can turn it and move it, and its children
     follow.
  5. The head and each arm are children of `body`. A turn of `body` turns the head and the arms.
     A clip can set the rotation of the head relative to the entity (`entity-animation.md`,
     EANIM-BLEND-004). The turn of `body` then does not turn the head.
- **Postconditions:** a turn of `root` turns the full model about the feet. A turn of `waist` turns
  the body, the head and the arms about the hip, and the legs stay. The front of the model is the
  side of negative Z.

Provenance: `documentation` (the files of CPR-MODEL-001). Kind: semantic. Confidence: high.

### CPR-MODEL-003: The second layer follows the first layer

- **Inputs:** the pose of a bone of the first layer.
- **Behavior:** each bone of the second layer is a child of the bone of the first layer of the
  same part. It has the same pivot. No clip of the player names a bone of the second layer.
- **Postconditions:** a hat, a jacket, a sleeve and a trouser leg stay around their part in each
  pose.

Provenance: `documentation` (the files of CPR-MODEL-001 and their clips). Kind: semantic. Confidence: high.

### CPR-MODEL-004: No bend

- **Inputs:** none.
- **Behavior:** each arm and each leg is one box of 12 model units on one bone. The body is one
  box on one bone. The model has no bend.
- **Postconditions:** an arm, a leg and the body stay straight in each pose.

Provenance: `design`. Kind: semantic. Confidence: high.

### CPR-MODEL-005: The bone set is stable

- **Inputs:** a later version of this document.
- **Behavior:**
  1. The bone names, the parents and the pivots are those of the pinned Bedrock pack
     (`entity-geometry.md`). They change only when the pinned version changes.
  2. The client adds no bone, and it does not rename or remove a bone.
- **Postconditions:** an animation that names only bones of CPR-MODEL-002 gives the same pose until
  the pinned version of the Bedrock pack changes.

Provenance: `design`. Kind: semantic. Confidence: high.

## 2. Skin

### CPR-SKIN-001: Skin images

- **Inputs:** a PNG image.
- **Behavior:**
  1. An image of 64 by 64 texels is a skin.
  2. An image of 64 by 32 texels is a legacy skin. CPR-SKIN-002 makes it a skin.
  3. An image of another size is not a skin. The client draws the default skin
     (CPR-SKIN-004).
  4. The client holds at most 256 skins at the same time. A player past them has the default
     skin of its model type (CPR-SKIN-004) until a skin frees (CPR-DEV-002).
- **Postconditions:** none.

Provenance: `documentation`. Kind: semantic. Confidence: high.

### CPR-SKIN-002: Legacy skins

- **Inputs:** a legacy skin.
- **Behavior:**
  1. The rows 0 to 31 of the skin are the rows of the legacy skin. The rows 32 to 63 are
     transparent.
  2. The left leg takes the texels of the right leg (UV `[0, 16]`). The left arm takes the
     texels of the right arm (UV `[40, 16]`).
  3. Each face of the left part is the face of the right part, mirrored left to right. The east
     face and the west face change places.
  4. When each texel of the hat rectangle `[32, 0, 32, 16]` has an alpha of 128 or more, the
     client sets the alpha of each texel of that rectangle to 0.
- **Postconditions:** a left limb of a legacy skin looks like the mirror image of the right limb.
  A legacy skin that fills the hat area with one opaque colour shows no hat.

Provenance: `documentation`. Kind: semantic. Confidence: high.

### CPR-SKIN-003: Opaque first layer

- **Inputs:** a skin.
- **Behavior:** the client sets the alpha of each texel of these rectangles to 255. Each
  rectangle is `[x, y, width, height]` in texels: `[0, 0, 32, 16]`, `[0, 16, 64, 16]` and
  `[16, 48, 32, 16]`. They hold the first layer of each part.
- **Postconditions:** a player has no hole in the first layer. A texel of the second layer with
  an alpha under the cutout limit of `client-entity-render.md`, CEREN-SURF-001, is not drawn.

Provenance: `documentation`. Kind: semantic. Confidence: medium.

### CPR-SKIN-004: Default skin

- **Inputs:** the model type; whether the client has a skin of the player.
- **Behavior:** while the client has no skin of the player, it draws the default skin of the
  model type: `minecraft:entity/player/wide/steve` for `wide`, and
  `minecraft:entity/player/slim/alex` for `slim`. The model type of a player with no profile is
  `wide`.
- **Postconditions:** a player is never drawn with no texture.

Provenance: `design` (CPR-DEV-001). Kind: semantic. Confidence: high.

### CPR-SKIN-005: Skin of a profile

- **Inputs:** the properties of the player in the player list (the action "add player").
- **Behavior:**
  1. The property `textures` holds base64 of a JSON object. Its field `textures.SKIN.url` is the
     address of the skin image.
  2. The model type is `slim` when `textures.SKIN.metadata.model` is `"slim"`, and `wide` in
     each other case.
  3. The client downloads the image only from the host `textures.minecraft.net`, always over
     HTTPS, and reads at most 1 MiB of it. A download that fails keeps the skin that the player
     has.
  4. Until the image arrives, the player keeps the skin that it has. A player with no skin has
     the default skin of its model type.
  5. The web client downloads no image (CPR-DEV-004). Its players take the model type of the
     profile and the default skin of that model type.
- **Postconditions:** a property with no `SKIN` gives no skin. The player then has the default
  skin `wide`.

Provenance: `documentation` (the public profile service of the game). Kind: wire for items 1
and 2, design for items 3 to 5. Confidence: high.

### CPR-SKIN-006: The skin and the model type replace two values of the client entity

- **Inputs:** the skin of the player (CPR-SKIN-001 to CPR-SKIN-005) and the model type.
- **Behavior:** the client makes these replacements for each player, by
  `client-entity-definition.md`, CENT-SEL-003:
  1. The skin replaces the texture `default`. A default skin of CPR-SKIN-004 also replaces it.
  2. For the model type `slim`, `geometry.humanoid.customSlim` replaces the geometry `default`. For
     `wide`, the geometry of the file stays.
  3. The client replaces no other texture and no other geometry. It draws no cape, because no render
     controller of a third-person view uses the geometry `cape`.
- **Postconditions:** the client never draws the image `textures/entity/steve` of the Bedrock pack.
  A change of the skin or of the model type does not restart a clip.

Provenance: `design`; `documentation` for the short names and the render controller. Kind: semantic.
Confidence: high.

## 3. Pose

The clips and the controllers of the files of CPR-MODEL-001 give the pose. CPR-POSE-001 to
CPR-POSE-003 state the visible result for the inputs of section 4. All rotations are animation
rotations in file space (`entity-animation.md`): a positive X rotation turns the front of a bone
down.

### CPR-POSE-001: Head

- **Inputs:** the queries `target_x_rotation` and `target_y_rotation`.
- **Behavior:**
  1. The head turns by the head pitch about X and by the head yaw less the body yaw about Y. This
     rotation is relative to the entity, so a turn of the body does not change it.
  2. When the player glides, the X rotation is −45 and not the pitch.
  3. When the player swims or crawls, the X rotation goes from the pitch to −45 with the variable
     `swim_amount`. The rotation is then relative to the body.
  4. When the player sleeps, the X rotation is 30, and the other rotations are 0.
- **Postconditions:** the body follows the movement and the head keeps its own yaw
  (`client-entities.md`, CENTS-BODY-002).

Provenance: `documentation` (`animations/humanoid.animation.json`, `animations/player.animation.json`
and the controller `controller.animation.humanoid.look_at_target`). Kind: semantic.
Confidence: high.

### CPR-POSE-002: Walk

- **Inputs:** the walk position `p` and the walk speed `s` of `client-entities.md`,
  CENTS-WALK-002; the variable `gliding_speed_value`, `g`.
- **Behavior:**
  1. With `c = cos(p × 38.17°)`, the parts turn about X by these angles in degrees:

| Part | Rotation about X |
|------|------------------|
| right leg | `80.22 × c × s / g` |
| left leg | `−80.22 × c × s / g` |
| right arm | `−57.3 × c × s / g` |
| left arm | `57.3 × c × s / g` |

  2. Each arm also turns about Z between 0 and 5.73 degrees away from the body, with the time
     `life_time`.
  3. The clips of a swim, of a crawl and of a sleep override the earlier clips. They replace the
     angles of the bones that they name.
- **Postconditions:** each arm swings against the leg of its side. A player that stands still has
  straight legs, and its arms move only by item 2.

Provenance: `documentation` (`entity/player.entity.json` and the clips `animation.player.move.arms`,
`animation.player.move.legs` and `animation.player.bob`). Kind: semantic. Confidence: high.

### CPR-POSE-003: Crouch

- **Inputs:** the query `is_sneaking` (CPR-IN-001).
- **Behavior:** when `is_sneaking` is `1.0`, the clip `animation.player.sneaking` leans the full model
  forward by 28 degrees about the feet and moves it. The legs turn back by 28 degrees, so they stay
  vertical. The head keeps its rotation relative to the entity. The client adds no move and no
  turn of its own.
- **Postconditions:** the body leans forward and the legs stay below it. The crouch starts and ends
  in one frame.

Provenance: `documentation` (the clip `animation.player.sneaking`). Kind: semantic.
Confidence: high.

### CPR-POSE-004: The owner of each transform

- **Inputs:** the state of the player.
- **Behavior:** each turn and each move of the full model has one owner: the placement or the files.
  The other side applies nothing for it.

| State | The placement applies | The files apply |
|-------|-----------------------|-----------------|
| each state | the position, the body yaw and the scale attribute | the script scale `0.9375`, through CENT-SCR-004 |
| walk | nothing more | the arms and the legs |
| crouch | nothing more | the lean, the root move and the legs |
| swim | nothing more | the root turn by `90 + pitch` with `swim_amount`, the root move, the arms, the legs and the head |
| crawl | nothing more | the root turn by `90` with `swim_amount`, the root move, the arms, the legs and the head |
| glide | the turn by the pitch and the lean of `player-pose.md`, POSE-REN-003 | the head and the slower walk |
| spin attack | the turn and the spin of POSE-REN-001 | the arms and the legs |
| sleep | nothing more | the root turn, the root move away from the pillow, and the head |
| death | the death tilt of `client-entity-render.md`, CEREN-PLACE-003 | nothing |
| upside-down name | the turn and the move of CEREN-PLACE-005 | nothing |
| ride | the seat position of `client-entities.md`, section 20 | the arms and the legs; the root move is 0 (CPR-IN-001) |

- **Postconditions:** no turn and no move of the full model applies two times.

Provenance: `documentation` for the right column (`animations/player.animation.json` and
`animations/humanoid.animation.json`); `design` for the middle column: no clip that the player plays
does those transforms. Kind: semantic. Confidence: medium.

## 4. Inputs and hosts

### CPR-IN-001: Queries that the client gives to the files of the player

- **Inputs:** the client state of the player.
- **Behavior:**
  1. The client gives these queries. `molang-queries.md` states each rule in full.

| Query | Value | Unit | Rule | Rate class | Default |
|-------|-------|------|------|------------|---------|
| `modified_distance_moved` | the walk position | walk units | MOLQ-WALK-001 | `entity_frame` | `0.0` |
| `modified_move_speed` | the walk speed, at most 1 | walk units per tick | MOLQ-WALK-001 | `entity_frame` | `0.0` |
| `target_x_rotation` | the pitch | degrees | MOLQ-ROT-001 | `entity_frame` | `0.0` |
| `target_y_rotation` | the head yaw less the body yaw | degrees | MOLQ-ROT-001 | `entity_frame` | `0.0` |
| `body_y_rotation` | the body yaw | degrees | MOLQ-ROT-001 | `entity_frame` | `0.0` |
| `sleep_rotation` | the direction of the bed | degrees | MOLQ-ROT-001 | `entity_tick` | `0.0` |
| `position_delta` | the move of the latest tick on one axis | blocks per tick | MOLQ-MOVE-001 | `entity_tick` | `0.0` |
| `life_time` | the age of the entity | seconds | MOLQ-TIME-001 | `entity_frame` | `0.0` |
| `frame_alpha` | the partial tick | 1 | MOLQ-TIME-001 | `frame` | `0.0` |
| `is_on_ground` | the ground flag | 0 or 1 | MOLQ-MOVE-001 | `entity_tick` | `0.0` |
| `is_alive` | the alive state | 0 or 1 | MOLQ-STATE-001 | `entity_tick` | `1.0` |
| `is_riding` | the player has a vehicle | 0 or 1 | MOLQ-STATE-001 | `entity_tick` | `0.0` |
| `is_sneaking` | the pose is `crouching` | 0 or 1 | MOLQ-STATE-001 | `entity_tick` | `0.0` |
| `is_swimming` | bit 4 of the shared flags | 0 or 1 | MOLQ-STATE-001 | `entity_tick` | `0.0` |
| `is_crawling` | the pose is `swimming` without bit 4 | 0 or 1 | MOLQ-STATE-003 | `entity_tick` | `0.0` |
| `is_gliding` | bit 7 of the shared flags | 0 or 1 | MOLQ-STATE-003 | `entity_tick` | `0.0` |
| `is_sleeping` | the pose is `sleeping` | 0 or 1 | MOLQ-STATE-003 | `entity_tick` | `0.0` |

  2. The client gives no value for the queries of this table. They are missing (`molang-queries.md`,
     MOLQ-HOST-002), so each reads as `0.0`:

| Missing queries | Reason |
|-----------------|--------|
| `get_equipped_item_name`, `equipped_item_any_tag`, `is_item_name_any`, `item_is_charged`, `item_remaining_use_duration`, `main_hand_item_use_duration`, `main_hand_item_max_duration` | the client draws no item in a hand |
| `blocking`, `is_charging`, `base_swing_duration`, `kinetic_weapon_delay`, `kinetic_weapon_dismount_duration`, `kinetic_weapon_knockback_duration`, `kinetic_weapon_damage_duration` | the client draws no use of an item |
| `has_head_gear` | the client draws no armour |
| `cape_flap_amount`, `get_root_locator_offset` | the client draws no cape |
| `is_emoting` | the client has no emotes |
| `is_spectator` | section 7, item 1 |
| `is_riding_any_entity_of_type` | the seat position of `client-entities.md`, section 20, is complete with no move of the model |
| `walk_distance`, `get_default_bone_pivot` | only clips of the first-person view read them |

  3. The expression `main_hand_item_use_duration / main_hand_item_max_duration` divides 0 by 0. Its
     result is `0.0` (`molang.md`).
  4. In the figure of section 5, `target_x_rotation` and `target_y_rotation` have the values of
     CPR-FIG-003.
- **Postconditions:** no clip of an item, of a shield or of a spear plays.

Provenance: `documentation` for the names (the files of CPR-MODEL-001); `design` for the choice of
the missing queries. Kind: semantic. Confidence: medium.

### CPR-IN-002: Variables that the client gives to the files of the player

- **Inputs:** the client state of the player.
- **Behavior:**
  1. The client writes each engine variable of `molang-queries.md`, MOLQ-VAR-001, before the scripts
     of the frame run. For a player, they are:

| Variable | Value | Unit | Rate class | Default |
|----------|-------|------|------------|---------|
| `attack_time` | the part of the arm swing that has gone (MOLQ-VAR-002); `0.0` when the client keeps no swing | 1 | `entity_frame` | `0.0` |
| `gliding_speed_value` | `player-pose.md`, POSE-REN-007 | 1 | `entity_tick` | `1.0` |
| `swim_amount` | `player-pose.md`, POSE-REN-006 | 1 | `entity_frame` | `0.0` |
| `damage_nearby_mobs` | the spin attack is on | 0 or 1 | `entity_tick` | `0.0` |
| `player_x_rotation` | the pitch | degrees | `entity_frame` | `0.0` |
| `is_first_person`, `map_face_icon`, `is_paperdoll` | `0.0` | 0 or 1 | `entity_tick` | `0.0` |

  2. These variables are missing, so each reads as `0.0`: `bob_animation`, `is_using_vr`,
     `short_arm_offset_left`, `short_arm_offset_right`, `is_vertical_splitscreen`,
     `is_horizontal_splitscreen`, `player_arm_height`, `is_holding_left`, `is_brandishing_spear`,
     `is_holding_spyglass`, `is_tooting_goat_horn`, `is_using_brush`, `use_item_interval_progress`,
     `use_item_startup_progress`, `charge_amount` and `is_sneaking`. The value
     `context.player_offhand_arm_height` is also missing.
  3. The client does not write a variable that an expression of the files writes.
- **Postconditions:** the controller `controller.animation.player.root` goes to its state
  `third_person` before the first pose. The client draws one layer, with the render controller
  `controller.render.player.third_person`.

Provenance: `documentation` for the names (no expression of the pack writes them); `design` for the
values. Kind: semantic. Confidence: medium.

### CPR-IN-003: References of the player file that have no definition

- **Inputs:** the map `animations` of the client entity `minecraft:player`.
- **Behavior:**
  1. The Bedrock pack has no definition for `controller.animation.player.base`,
     `controller.animation.player.hudplayer` and `animation.humanoid.fishing_rod`.
  2. Each of the three is a content error of one short name. The client ignores that short name and
     loads the remaining file (`client-entity-definition.md`, CENT-FILE-001, item 4). The client must draw the
     player.
  3. The other clips and controllers of the map are in the pack. Their files include
     `animations/skeleton.animation.json` and
     `animation_controllers/persona.animation_controllers.json`.
- **Postconditions:** the missing definitions do not change the picture. No state of
  `controller.animation.player.root` plays one of the three short names.

Provenance: `documentation` (the Bedrock pack). Kind: semantic. Confidence: high.

### CPR-HOST-001: A player with no server

- **Inputs:** a UUID, a placement, the model type and the skin image that a host gives.
- **Behavior:**
  1. The host adds the player as a living client entity of the type `minecraft:player`. No
     packet of a server names it.
  2. The player ticks, turns and walks as a player that a server adds.
  3. A move of the host acts as a teleport of the server (`client-entities.md`, CENTS-MOVE-004):
     the player travels to the new placement over its update interval, or it is there at once
     when the distance is more than 64 blocks. As for a teleport, that snap keeps an active
     path, which moves with the player (CENTS-INTERP-003, item 3).
  4. The host can change the skin or the model type at any time. The next frame draws the change.
  5. When the host removes the player, its skin layer becomes free (CPR-DEV-002).
- **Postconditions:** the observer is a user of the library. The rules of sections 1 to 3 apply.

Provenance: `design`. Kind: semantic. Confidence: high.

## 5. Figure in the inventory screen

A player expects to see the local player as a figure in the dark rectangle of the inventory
image. The figure turns its body and its head to the mouse. It shows the skin, the crouch and the
walk of the local player. It does not take the light of the world.

All positions of this section are GUI positions in GUI units, with `y` down. A direction uses the
screen axes: +X to the right, +Y to the top of the screen and +Z toward the viewer.

### CPR-FIG-001: Figure rectangle

- **Inputs:** the image origin (`ix`, `iy`).
- **Behavior:**
  1. The figure rectangle has the left edge `ix + 26` and the top edge `iy + 8`. It is 49 GUI
     units wide and 70 GUI units high. The right edge is `ix + 75` and the bottom edge `iy + 78`.
  2. The client draws the figure only inside the figure rectangle. A part of the model outside
     the rectangle does not show.
  3. The client draws the figure at the resolution of window pixels, not of GUI units. An edge of
     the model can be between two GUI units.
- **Postconditions:** the figure rectangle is between the armour slots and the crafting grid. The
  figure never covers a slot.

Provenance: `source_suggested`. Kind: layout. Confidence: medium.

### CPR-FIG-002: Size and position of the figure

- **Inputs:** the image origin (`ix`, `iy`); the pose of the local player; the box height `h` and
  the eye height `e` of the player in that pose before the scale attribute (`entity-physics.md`,
  PHY-BOX-004).
- **Behavior:**
  1. Let `cx = ix + 50.5` and `cy = iy + 43`. This is the centre of the figure rectangle.
  2. The feet point is (`cx`, `cy + (h / 2 + 0.0625) · 30`). The client puts the position of the
     player at the feet point.
  3. The eye point is (`cx`, `qy`), with `qy` = the `y` of the feet point less `e · 30`.
  4. The model has the size that it has in the world when the scale attribute is 1. One block
     is 30 GUI units.
  5. The projection is parallel. The figure has no perspective.
  6. With the mouse at the eye point, the front of the figure faces the viewer. The top of the
     model points to the top of the screen.
- **Postconditions:** the points of the figure have these `y` values:

| Pose | `h` | `e` | Feet point | Eye point |
|------|-----|-----|------------|-----------|
| `standing` | 1.8 | 1.62 | `iy + 71.875` | `iy + 23.275` |
| `crouching` | 1.5 | 1.27 | `iy + 67.375` | `iy + 29.275` |

Provenance: `source_suggested`. Kind: layout. Confidence: medium.

### CPR-FIG-003: The figure turns to the mouse

- **Inputs:** the mouse position (`mx`, `my`); the eye point (`cx`, `qy`) of CPR-FIG-002.
- **Behavior:**
  1. Let `dx = mx − cx` and `dy = qy − my`. `dy` is positive when the mouse is above the eye
     point.
  2. Let `a = 20 · atan(dx / 40)` and `t = 20 · atan(dy / 40)`. The function `atan` gives
     radians. The client uses `a` and `t` as angles in degrees.
  3. The body turns by `a` degrees about the vertical axis of the model. A positive `a` turns the
     front of the figure to the right of the screen.
  4. The head turns by `a` degrees relative to the body, in the direction of the body turn. This
     angle replaces the head yaw less the body yaw of CPR-POSE-001.
  5. The head pitch of CPR-POSE-001 is `−t`. A positive `t` turns the head up relative to the
     body.
  6. Then the full model turns by `t` degrees about the X axis of the screen through the feet
     point. A positive `t` moves the top of the model away from the viewer.
- **Postconditions:**
  - With the mouse at the eye point, the figure looks straight at the viewer.
  - Relative to the viewer, the head turns twice as far as the body: `2 · a` and `2 · t`.
  - `a` and `t` are always less than 31.4159 degrees in magnitude. They change in steps of the
    mouse position.
  - The figure turns to the mouse at each position in the window, also outside the inventory
    image.
  - After the pointer leaves the window, the figure uses the mouse position of
    `client-widget.md`, WID-PTR-005. It does not turn back to face the viewer.
  - While a mouse button is down, the figure follows the pointer also outside the window. The
    mouse position can then be negative, or more than W or H.
  - While no mouse button is down, the figure keeps the pose of the last mouse position in the
    window. It keeps that pose until the pointer comes back.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. The point that the figure
keeps after an exit with no button down has the kind unspecified (WID-PTR-005, item 3).

### CPR-FIG-004: State of the local player in the figure

- **Inputs:** the frame values of the local player (`client-entities.md`, CENTS-FRAME-001).
- **Behavior:** the client draws the figure by the rules of sections 1 to 3 and of
  `client-entity-render.md`, with these values:

| State | The figure |
|-------|------------|
| skin and model type | the skin and the model type of the local player: CPR-SKIN-004 and CPR-SKIN-005, with the entry of the player list for the UUID of the local player |
| second layer | shows (CPR-MODEL-001, item 5) |
| crouch | shows (CPR-POSE-003), with the box height and the eye height of the pose `crouching` (CPR-FIG-002) |
| walk | shows (CPR-POSE-002), with the walk position and the walk speed of the local player in the current frame (CPR-DEV-007) |
| time | the figure has no clock of its own: it uses the entity clock and the partial tick of the local player (CPR-DEV-007). When the local player is a stopped entity (`client-entities.md`, CENTS-TIME-005), the animations of the figure stand still |
| body yaw, head yaw, pitch | CPR-FIG-003 replaces them |
| hurt | the red overlay of CEREN-SURF-004 shows |
| on fire | no flames show (CPR-DEV-005); the light does not change (CPR-FIG-005) |
| invisibility | CEREN-VIS-001 applies, with the local player as the entity and as the viewer |
| scale attribute | no effect: the model has the scale 1 (CPR-FIG-002) |
| shadow | none |

- **Postconditions:** an invisible local player with no team sees no model in the figure. In a
  team that can see friendly invisible members, the figure is translucent. The arms of the figure have
  the same phase as the arms of the model of the local player in third person.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium.

### CPR-FIG-005: Light of the figure

- **Inputs:** the lightmap of the client world.
- **Behavior:**
  1. The figure has the block light 15 and the sky light 15. The client applies the lightmap of
     CEREN-SURF-003, item 3, to these levels. No coloured light tint and no fog apply.
  2. The face factor of CEREN-SURF-002, items 3 to 5, applies with two other light directions.
     In screen axes, they are `L0 = normalize(0.2, 1, 1)` and `L1 = normalize(−0.2, 1, 0)`.
  3. The light directions stay fixed on the screen. They do not turn with the figure, and the
     dimension does not change them.
- **Postconditions:** the face factor is 0.8201 for a face that points to the viewer, 1 for a face
  that points up, 0.4840 to the right, 0.5177 to the left and 0.4 down.

Provenance: `source_suggested`. Kind: layout. Confidence: medium.

### CPR-FIG-006: Draw order of the figure

- **Inputs:** the inventory screen.
- **Behavior:** the figure is in front of the inventory image. The cursor stack and a tooltip are
  in front of the figure.
- **Postconditions:** a tooltip or the cursor stack over the figure rectangle covers the figure.

Provenance: `source_suggested`. Kind: layout. Confidence: medium.

## 6. Intentional deviations

### CPR-DEV-001: One default skin for each model type

- **Rule:** CPR-SKIN-004.
- **Reference:** the reference selects the default skin from the UUID of the player, among
  several default skins of both model types.
- **Visible to the client:** yes. A player with no skin is always Steve or Alex.
- **Test:** none.

### CPR-DEV-002: A fixed number of skins

- **Rule:** CPR-SKIN-001, item 4.
- **Reference:** the reference has no limit.
- **Visible to the client:** yes, only with more than 256 players with skins in view at the same
  time. A player past the limit has the default skin.
- **Test:** none.

### CPR-DEV-003: All skin parts show

- **Rule:** CPR-MODEL-001, item 5.
- **Reference:** a player can hide each part of the second layer.
- **Visible to the client:** yes. A hidden part shows.
- **Test:** none.

### CPR-DEV-004: No skin download on the web

- **Rule:** CPR-SKIN-005, item 5.
- **Reference:** the reference downloads the skin of each profile.
- **Visible to the client:** yes, only in the web client. Each player there is Steve or Alex.
- **Test:** none.

### CPR-DEV-005: No flames on the figure

- **Rule:** CPR-FIG-004, the row "on fire", also through `client-creative-inventory.md`,
  CCI-LAY-007.
- **Reference:** the reference draws the flames of a burning entity over the figure.
- **Visible to the client:** yes, while the local player burns and a screen shows the figure.
- **Test:** a screenshot test against the reference uses a local player that does not burn.

### CPR-DEV-006: The eye point with the scale attribute

- **Rule:** CPR-FIG-002, item 3, also through `client-creative-inventory.md`, CCI-LAY-007.
- **Reference:** the reference draws the model with a scale of 1, but it computes the eye point
  with the eye height after the scale attribute. With a scale of 2, the eye point is 48.6 GUI
  units above the eye of the figure. In the creative screen, it is 32.4 GUI units above. The
  figure then does not look at the mouse.
- **Visible to the client:** yes, only when the scale attribute of the local player is not 1.
- **Test:** a screenshot test against the reference uses a scale attribute of 1.

### CPR-DEV-007: The figure moves in each frame

- **Rule:** CPR-FIG-004, the rows "walk" and "time", also through `client-creative-inventory.md`,
  CCI-LAY-007.
- **Reference:** the reference draws the figure from the state of the local player with the partial
  tick 1 in each frame. These are the values at the end of the current tick. The arms and the legs of
  the figure move only 20 times each second.
- **Reason:** the model of the local player in the world moves in each frame, and the figure shows the
  same player.
- **Visible to the client:** yes, while a screen shows the figure at more than 20 frames each second.
  The walk and the slow movement of the arms of a player that stands still show it.
- **Bug reference:** none.
- **Test:** a screenshot test against the reference uses a local player that stands still. It compares
  the arms only in a frame with the partial tick 1.

### CPR-DEV-008: The player looks and moves as in Bedrock

- **Rule:** CPR-MODEL-001, CPR-MODEL-002, CPR-POSE-001 to CPR-POSE-004.
- **Reference:** the Java client differs in these points:
  - the arms of a slim model are half a model unit higher, and the first layer of its left leg is not
    mirrored;
  - a crouch leans only the body, and moves and turns the other parts by other values;
  - the arms and the legs of a swim take their phase from the walk position, not from the time;
  - a crawl in the water follows the pitch;
  - the head of a player that sleeps does not bend, and the model is 0.11 block farther from the
    pillow.
- **Reason:** the client uses the original Bedrock files, and one source gives the shape and the motion.
- **Visible to the client:** yes, for each player that the client draws.
- **Bug reference:** none.
- **Test:** a differential test does not compare the model or the pose of a player with the Java
  client. A test compares the position, the yaw and the placement column of CPR-POSE-004.

## 7. Unresolved

1. A spectator that another spectator sees: the Java client and Bedrock show only the head and the
   hat. The render controller of Bedrock also has the alpha 0.3, and CEREN-VIS-001 gives an invisible
   entity a tint with a low alpha. The public sources do not state how the two values combine. A
   product of the two is too low for the player to show. Selected behaviour: `is_spectator` is
   missing, and the client draws the full model translucent by CEREN-VIS-001.
2. After a crawl ends, `swim_amount` falls to 0 in at most 12 ticks. In this time, the swim clip of the
   file still plays, so the arms do the swim stroke for a moment. The public sources do not state if
   the Bedrock engine sets the variable to 0 at once. Selected behaviour: the variable follows
   `player-pose.md`, POSE-REN-006.
3. The file moves the root of a rider by −3 model units in a boat, a minecart and on a strider. The
   seat of the Bedrock behaviour pack can be different from the seat of `client-entities.md`, section 20.
   Selected behaviour: `is_riding_any_entity_of_type` is missing, so the seat rule alone gives the
   position.
