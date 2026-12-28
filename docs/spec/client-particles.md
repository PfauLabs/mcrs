# Particles of the client: behavioural specification

Version: see `assets/minecraft/version.json`. Wire packet IDs: `assets/mcrs/reports/packets.json`.
Particle registry IDs: `assets/mcrs/reports/registries.json`.

This document states how the client ingests `level_particles`, spawns block-breaking and digging
particles, loads particle definitions, ticks particle physics, lights and orients quads, applies
the particle status option, and enforces per-group caps. Wire encoding of particle types and their
options is stated in `particle-options.md`. Client-side block-break timing and sound triggers are
stated in `client-block-breaking.md`. Precipitation particle spawning is outside this document. It
does not prescribe an architecture.

## 0. Conventions

### 0.1 Terms

- **Particle type**: an entry in `minecraft:particle_type` (`particle-options.md`, section 0.1).
- **Particle options**: the type ID and option payload decoded per `particle-options.md`,
  `PTO-NET-001` and `PTO-NET-002`.
- **Override limiter**: the boolean flag indicating a particle spawns regardless of the 32-block
  distance check and the `minimal` particle status setting.
- **Always show**: the boolean flag allowing occasional spawns under the `minimal` particle status
  option (`CPTC-CAP-001`).
- **Particle definition**: the resource pack JSON file `assets/minecraft/particles/<path>.json`
  listing sprite identifiers for a particle type.
- **Particle group**: the render bucket a particle belongs to: single-quad, item-pickup,
  elder-guardian, or non-rendered.
- **Quad layer**: the atlas-and-translucency batch inside the single-quad group.
- **Particle status**: the user video option with values `all` (`0`), `decreased` (`1`), and
  `minimal` (`2`).
- **Packed light**: `(block << 4) | (sky << 20)` where `block` and `sky` are integers in `[0, 15]`.
- **Previous position** (`prev_x`, `prev_y`, `prev_z`): the particle position stored at the start
  of its previous tick, used for frame interpolation.
- **Previous roll** (`prev_roll`): the particle Z-axis roll angle stored at the start of its
  previous tick.
- **Physics enabled**: whether the particle checks axis-aligned world block collisions when moving.
- **Collision stop**: latched flag set when vertical movement is blocked below `1e-5` blocks,
  preventing further displacement.
- **Horizontal boost when blocked**: per-type option that multiplies horizontal velocity by `1.1`
  when vertical position stays unchanged during a tick.
- **Per-type cap key**: optional counter shared across particles of a limited visual effect (such
  as spore or sonic-boom caps).

### 0.2 Provenance and kinds

The labels of `registry.md`, section 0.3, apply. The kinds of rule are those of `README.md`,
section "Semantics, not accidents". Facts verified from `assets/mcrs/reports/packets.json` or
`assets/mcrs/reports/registries.json` carry `black_box_confirmed`. Behaviour read from the reference
without a live client run carries `source_suggested`.

### 0.3 ID prefixes

| Prefix | Subject |
|--------|---------|
| `CPTC-NET` | wire ingestion of `level_particles` and distance filtering |
| `CPTC-LIFE` | particle definitions, sprite selection, lifecycle, and physics |
| `CPTC-BLK` | client-spawned block destroy and digging hit-face particles |
| `CPTC-REN` | groups, quad layers, billboard orientation, culling, and lighting |
| `CPTC-CAP` | particle status option, per-group cap, and reservoir sampling |
| `CPTC-DEV` | intentional deviations |
| `CPTC-EXP` | verification experiments |

### 0.4 Packet and registry IDs cited

All IDs below come from `assets/mcrs/reports/packets.json` and
`assets/mcrs/reports/registries.json`.

| Kind | Identifier | Protocol ID |
|------|------------|-------------|
| Packet (clientbound, `play`) | `minecraft:level_event` | `48` |
| Packet (clientbound, `play`) | `minecraft:level_particles` | `49` |
| Particle type | `minecraft:block` | `1` |
| Particle type | `minecraft:copper_fire_flame` | `12` |
| Particle type | `minecraft:damage_indicator` | `14` |
| Particle type | `minecraft:elder_guardian` | `24` |
| Particle type | `minecraft:explosion_emitter` | `29` |
| Particle type | `minecraft:explosion` | `30` |
| Particle type | `minecraft:flame` | `40` |
| Particle type | `minecraft:soul_fire_flame` | `51` |
| Particle type | `minecraft:poof` | `69` |
| Particle type | `minecraft:dust_pillar` | `121` |
| Particle type | `minecraft:block_crumble` | `125` |

The registry `minecraft:particle_type` contains 128 entries in this version.

Provenance: `black_box_confirmed` (`assets/mcrs/reports/packets.json`,
`assets/mcrs/reports/registries.json`). Kind: wire. Confidence: high.

### 0.5 Scope

In scope: `level_particles` packet decoding and spawn expansion, distance gating, particle
definitions and reload, physics and collision, block-break and digging particles, quad layers,
billboard modes, lighting, particle status filtering, and per-group caps.

Out of scope:
- option codecs for individual particle types (`particle-options.md`);
- block-break timing, prediction, and hit/break sounds (`client-block-breaking.md`);
- explosion packet format (`explosions.md`);
- precipitation particle emission rules (separate weather specification).

---

## 1. Wire ingestion (`level_particles`)

### CPTC-NET-001: Wire layout of `minecraft:level_particles` (`49`)

- **Observer:** the vanilla client decoding a `play` clientbound packet.
- **Inputs:** packet payload bytes for clientbound ID `49`.
- **Behavior:** decode fields in this exact order:

| Order | Field | Wire type | Meaning |
|-------|-------|-----------|---------|
| 1 | `particle` | particle (`PTO-NET-001`) | particle type ID and type-specific options |
| 2 | `override_limiter` | Boolean | bypasses distance and `minimal` status checks |
| 3 | `always_show` | Boolean | enables 1-in-10 promotion from `minimal` status |
| 4 | `x` | Double | origin X |
| 5 | `y` | Double | origin Y |
| 6 | `z` | Double | origin Z |
| 7 | `x_dist` | Float | X spread (or velocity scale when `count == 0`) |
| 8 | `y_dist` | Float | Y spread (or velocity scale when `count == 0`) |
| 9 | `z_dist` | Float | Z spread (or velocity scale when `count == 0`) |
| 10 | `x_max_speed` | Float | X speed parameter |
| 11 | `y_max_speed` | Float | Y speed parameter |
| 12 | `z_max_speed` | Float | Z speed parameter |
| 13 | `count` | VarInt | particle count (`0` means one exact-velocity spawn) |
| 14 | `randomization_type` | VarInt enum | `0` = `default`, `1` = `alternative`, `2` = `alternative_with_speed` |

- **Postconditions:** packet ID `49` matches `assets/mcrs/reports/packets.json`. An unknown
  particle type ID or invalid `randomization_type` is a decode error (`PTO-NET-001`).

Provenance: `black_box_confirmed` for packet ID `49` (`assets/mcrs/reports/packets.json`);
`source_suggested` for the field list and enum IDs. Kind: wire. Confidence: medium. Experiment:
`CPTC-EXP-001`.

### CPTC-NET-002: Expansion of count, spread, and speed

- **Observer:** a player viewing particles spawned by `level_particles`.
- **Inputs:** decoded packet fields of `CPTC-NET-001`; client random generator.
- **Behavior:**
  1. When `count == 0`, spawn one particle at `(x, y, z)` with velocity
     `(x_max_speed × x_dist, y_max_speed × y_dist, z_max_speed × z_dist)`.
  2. When `count > 0` and `randomization_type` is `default` (`0`), repeat `count` times:
     - Position offset on each axis: standard normal draw (mean `0`, variance `1`) multiplied by
       `dist_axis`.
     - Velocity on each axis: standard normal draw multiplied by `max_speed_axis`.
  3. When `count > 0` and `randomization_type` is `alternative` (`1`), repeat `count` times:
     - Position offset on each axis: uniform draw in `[0, 1)` multiplied by `dist_axis`.
     - Velocity on each axis: `max_speed_axis`.
  4. When `count > 0` and `randomization_type` is `alternative_with_speed` (`2`), repeat `count`
     times:
     - Position offset on each axis: uniform draw in `[0, 1)` multiplied by `dist_axis`.
     - Velocity on each axis: `max_speed_axis` multiplied by a uniform draw in `[0, 1)`.
  5. If spawning one repetition fails due to invalid particle parameters, stop processing the
     remaining repetitions of that packet.
- **Postconditions:** `count == 0` encodes an exact velocity vector; `count > 0` selects Gaussian
  or uniform sampling according to `randomization_type`.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: `CPTC-EXP-001`.

### CPTC-NET-003: Distance limit and type-level override

- **Observer:** a player near or far from a particle spawn position.
- **Inputs:** spawn position `(x, y, z)`; camera position; packet `override_limiter`; particle
  type `override_limiter` flag; `always_show`; particle status (`CPTC-CAP-001`).
- **Behavior:**
  1. Compute effective override as `type_override_limiter || packet_override_limiter`.
  2. If effective override is true, create the particle immediately regardless of camera distance
     or particle status.
  3. Otherwise:
     - Compute squared Euclidean distance from camera position to `(x, y, z)`.
     - If squared distance is strictly greater than `1024.0` (distance `> 32.0` blocks), drop the
       spawn.
     - Evaluate effective particle status from `always_show` (`CPTC-CAP-001`). If the effective
       status is `minimal`, drop the spawn.
     - Otherwise create the particle.
  4. Type-level override is enabled for `damage_indicator`, `elder_guardian`, `explosion_emitter`,
     `explosion`, `gust`, `gust_emitter_large`, `gust_emitter_small`, `sonic_boom`,
     `sculk_charge_pop`, `poof`, `spit`, `squid_ink`, `sweep_attack`, `campfire_cosy_smoke`,
     `campfire_signal_smoke`, `glow_squid_ink`, `glow`, `wax_on`, `wax_off`, `electric_spark`,
     `scrape`, `trial_spawner_detection`, `vault_connection`, and `ominous_spawning`.
- **Postconditions:** non-override particles farther than 32 blocks from the camera never enter any
  particle group.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: `CPTC-EXP-002`.

---

## 2. Definitions, lifecycle, and physics

### CPTC-LIFE-001: Particle definition files and sprite sets

- **Observer:** a player or resource pack supplying particle textures.
- **Inputs:** resource pack files matching `assets/<ns>/particles/<path>.json`; the particles
  texture atlas.
- **Behavior:**
  1. Each JSON file defines an optional array field `textures` containing sprite identifiers (for
     example `["minecraft:generic_7", ..., "minecraft:generic_0"]`). An absent `textures` field
     yields an empty list.
  2. Resource IDs map `assets/<ns>/particles/<path>.json` to particle type `<ns>:<path>`.
  3. On reload, for each registered sprite-backed particle type:
     - Resolve each sprite identifier against the particles atlas; substitute the atlas missing
       sprite for any missing identifier.
     - If the resolved list is empty, insert one missing sprite entry.
  4. Definitions whose ID does not correspond to a sprite-backed particle type have no effect.
  5. Reloading particle resources clears all active particles, pending queued particles, tracking
     emitters, and per-limit counters.
  6. Sprite selection supports:
     - **age-scaled frame:** index `age × (size − 1) / lifetime` (integer division);
     - **random frame:** uniform random index in `[0, size)`.
- **Postconditions:** multi-frame particles (such as smoke) step cleanly across their sprite list
  from spawn (`age == 0`) to end of life.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: `CPTC-EXP-003`.

### CPTC-LIFE-002: Default spawn state and lifetime

- **Observer:** a player watching particle size, velocity jitter, and duration.
- **Inputs:** spawn position `(x, y, z)`; optional initial velocity `(in_vx, in_vy, in_vz)`.
- **Behavior:**
  1. Default bounding box size is `0.2 × 0.2` blocks, centered horizontally on `(x, z)` with bottom
     at `y`.
  2. Previous position `(prev_x, prev_y, prev_z)` starts equal to `(x, y, z)`.
  3. Default lifetime in ticks is `floor(4.0 / (r × 0.9 + 0.1))` where `r` is a uniform draw in
     `[0, 1)` (range `4` to `40` ticks).
  4. Spawns that provide an initial velocity add random jitter:
     - For each axis: `v = in_v + (r × 2.0 − 1.0) × 0.4` with an independent uniform draw `r` in
       `[0, 1)`.
     - Let `speed = (r1 + r2 + 1.0) × 0.15` (two independent uniform draws in `[0, 1)`) and
       `len = sqrt(vx² + vy² + vz²)`.
     - Set `vx = vx / len × speed × 0.4`, `vy = vy / len × speed × 0.4 + 0.1`,
       `vz = vz / len × speed × 0.4`.
  5. Scaling by factor `k` multiplies bounding box width and height by `k` (and on quad particles
     multiplies `quad_size` by `k`).
  6. Default `quad_size` on single-quad particles is `0.1 × (r × 0.5 + 0.5) × 2.0` with uniform `r`
     in `[0, 1)` (range `[0.1, 0.2)`).
  7. Default physics values are `gravity = 0.0`, `friction = 0.98`, physics enabled (`true`), and
     horizontal boost when blocked disabled (`false`).
- **Postconditions:** individual particle types override lifetime, gravity, friction, size, and
  colour after base construction.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: `CPTC-EXP-003`.

### CPTC-LIFE-003: Tick update, collision, and removal

- **Observer:** a player watching particle motion over ticks.
- **Inputs:** current particle state; client world block collision shapes.
- **Behavior:** in each client tick, the particle engine ticks every active particle, then ticks
  every tracking emitter (removing dead emitters), then drains the pending-add queue into groups
  (enforcing `CPTC-CAP-002`). For each base particle tick:
  1. Save `(prev_x, prev_y, prev_z) = (x, y, z)`.
  2. Test `age++ >= lifetime`. If true, mark the particle removed and stop.
  3. Subtract `0.04 × gravity` from `vy`.
  4. Move by `(vx, vy, vz)`:
     - If collision stop is latched, skip movement.
     - If physics is enabled, velocity is non-zero, and `vx² + vy² + vz² < 100.0`, resolve
       axis-aligned bounding box collision against world blocks.
     - Move the bounding box by the resolved delta and update `(x, y, z)` to bottom center.
     - If `|orig_vy| >= 1e-5` and `|resolved_vy| < 1e-5`, latch collision stop.
     - Set `on_ground = (orig_vy != resolved_vy) && (orig_vy < 0.0)`.
     - If `orig_vx != resolved_vx`, set `vx = 0.0`. If `orig_vz != resolved_vz`, set `vz = 0.0`.
  5. If horizontal boost when blocked is enabled and `y == prev_y`, multiply `vx` and `vz` by
     `1.1`.
  6. Multiply `vx`, `vy`, `vz` by `friction`.
  7. If `on_ground` is true, multiply `vx` and `vz` by `0.7`.
  8. Particles marked removed are dropped from their group at the end of the group tick step, and
     any tracked per-type cap count decrements by `1`.
- **Postconditions:** particles fall under gravity, stop cleanly on solid surfaces, lose horizontal
  momentum on contact, and expire once `age` reaches `lifetime`.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: `CPTC-EXP-003`.

---

## 3. Block-breaking and digging particles

### CPTC-BLK-001: Terrain particle appearance and tinting

- **Observer:** a player breaking blocks or seeing `block` / `block_crumble` / `dust_pillar`
  particles.
- **Inputs:** block state; block position; world biome and block tint source.
- **Behavior:**
  1. Look up the particle sprite from the block state model set.
  2. Set `gravity = 1.0`.
  3. Set base RGB colour to `(0.6, 0.6, 0.6)`.
  4. If the block state has a tint source at tint index `0`, query its terrain-particle RGB colour
     and multiply each channel (`r`, `g`, `b`) by `channel / 255.0`.
  5. Divide `quad_size` by `2.0`.
  6. Choose random sub-UV offsets `uo` and `vo`, each uniform in `[0, 3)`. Render a `1/4 × 1/4`
     crop of the sprite using `u0 = sprite.u((uo + 1) / 4)`, `u1 = sprite.u(uo / 4)`,
     `v0 = sprite.v(vo / 4)`, `v1 = sprite.v((vo + 1) / 4)`.
  7. Select the opaque or translucent terrain quad layer from the sprite translucency
     (`CPTC-REN-002`).
- **Postconditions:** grass and foliage break fragments carry biome/block tint, and each fragment
  shows a random quarter-tile of the block particle texture.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: `CPTC-EXP-004`.

### CPTC-BLK-002: Wire block particle variants (`block`, `block_crumble`, `dust_pillar`)

- **Observer:** a player seeing `level_particles` carrying block particle options.
- **Inputs:** block state from `particle-options.md`, `PTO-NET-002`; position; initial velocity
  with vertical component `in_vy`.
- **Behavior:**
  1. Spawn nothing when the block state is air, `minecraft:moving_piston`, or has terrain particles
     disabled.
  2. `minecraft:block` (`1`): spawn a terrain particle (`CPTC-BLK-001`) with normal jittered
     velocity and lifetime.
  3. `minecraft:block_crumble` (`125`): spawn a terrain particle with velocity forced to
     `(0.0, 0.0, 0.0)` and lifetime chosen uniformly as an integer in `[1, 10]`.
  4. `minecraft:dust_pillar` (`121`): spawn a terrain particle with velocity
     `(g_x / 30.0, in_vy + g_y / 2.0, g_z / 30.0)`, where `g_x`, `g_y`, `g_z` are independent
     standard normal draws (mean `0`, variance `1`), and lifetime chosen uniformly as an integer in
     `[20, 39]`.
- **Postconditions:** `block_crumble` fragments hang in place briefly before expiring, while
  `dust_pillar` fragments erupt vertically.

Provenance: `black_box_confirmed` for registry IDs (`assets/mcrs/reports/registries.json`);
`source_suggested` for particle behaviour. Kind: semantic. Confidence: medium. Experiment:
`CPTC-EXP-004`.

### CPTC-BLK-003: Destroy-block burst (`level_event` `2001` and local break)

- **Observer:** a player breaking a block or observing another player break a block.
- **Inputs:** block position; destroyed block state (`client-block-breaking.md`, `CBK-EFF-001`).
- **Behavior:**
  1. On `level_event` (`48`) with type `2001` (or on local predicted break), play the break sound
     per `CBK-EFF-001` and spawn the destroy-block burst for the decoded block state.
  2. If the block state is air or disables terrain particles, spawn zero particles.
  3. For each axis-aligned box `[x1, y1, z1, x2, y2, z2]` of the block outline shape:
     - Compute `wx = min(1.0, x2 − x1)`, `wy = min(1.0, y2 − y1)`, `wz = min(1.0, z2 − z1)`.
     - Compute grid counts `nx = max(2, ceil(wx / 0.25))`, `ny = max(2, ceil(wy / 0.25))`,
       `nz = max(2, ceil(wz / 0.25))`.
     - For each cell `(ix, iy, iz)`: let `rx = (ix + 0.5) / nx`, `ry = (iy + 0.5) / ny`,
       `rz = (iz + 0.5) / nz`. Spawn one terrain particle at
       `(pos.x + rx × wx + x1, pos.y + ry × wy + y1, pos.z + rz × wz + z1)` with input velocity
       `(rx − 0.5, ry − 0.5, rz − 0.5)`.
- **Postconditions:** a full `1 × 1 × 1` block spawns `4 × 4 × 4 = 64` terrain particles bursting
  outward from the block volume. Destroy-block bursts add directly to the particle engine and bypass
  the `minimal` particle status check (still subject to `CPTC-CAP-002`).

Provenance: `black_box_confirmed` for `level_event` packet ID `48`
(`assets/mcrs/reports/packets.json`); `source_suggested` for burst geometry and count. Kind:
semantic. Confidence: medium. Experiment: `CPTC-EXP-004`.

### CPTC-BLK-004: Digging hit-face particles (`level_event` `2019` and `2020`)

- **Observer:** a player digging a block or watching another player dig (`client-block-breaking.md`,
  `CBK-EFF-004`, `CBK-SRV-008`).
- **Inputs:** block position; hit face direction (`0` down .. `5` east, clamped to `[0, 5]`);
  event type (`2020` also plays the hit sound; `2019` spawns only the particle).
- **Behavior:**
  1. Look up the current block state at the position. Do nothing if it is air.
  2. If the block render shape is invisible or terrain particles are disabled, spawn zero particles.
  3. Read the bounding box `[min_x..max_x, min_y..max_y, min_z..max_z]` of the block outline shape.
  4. Sample a random position inside the bounds inset by `0.1` on each axis:
     `pos_axis + rand × (max − min − 0.2) + 0.1 + min`.
  5. Snap the coordinate on the hit face axis outside the face by `0.1`:
     - `down`: `y + min_y − 0.1`; `up`: `y + max_y + 0.1`;
     - `north`: `z + min_z − 0.1`; `south`: `z + max_z + 0.1`;
     - `west`: `x + min_x − 0.1`; `east`: `x + max_x + 0.1`.
  6. Spawn one terrain particle with zero input velocity, then rescale velocity by factor `0.2`
     (`vx *= 0.2`, `vy = (vy − 0.1) × 0.2 + 0.1`, `vz *= 0.2`) and multiply bounding box size and
     `quad_size` by `0.6`.
- **Postconditions:** each digging tick emits one small block fragment just outside the struck face.

Provenance: `black_box_confirmed` for `level_event` packet ID `48`
(`assets/mcrs/reports/packets.json`); `source_suggested` for digging particle placement and scale.
Kind: semantic. Confidence: medium. Experiment: `CPTC-EXP-004`.

---

## 4. Rendering, orientation, and lighting

### CPTC-REN-001: Particle groups and render order

- **Observer:** a player viewing overlapping particles.
- **Inputs:** active particle groups.
- **Behavior:**
  1. Particles belong to one of four groups: single-quad, item-pickup, elder-guardian, or
     non-rendered.
  2. Extraction runs in this fixed order: single-quad, item-pickup, elder-guardian. Non-rendered
     particles tick normally (for example emitters) and emit no render geometry.
- **Postconditions:** particle render order is deterministic across frames.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: `CPTC-EXP-007`.

### CPTC-REN-002: Quad layers by atlas and translucency

- **Observer:** a player viewing terrain, item, and custom particles.
- **Inputs:** particle sprite atlas location and sprite translucency flag.
- **Behavior:** select the quad layer from this matrix:

| Atlas | Opaque pipeline | Translucent pipeline |
|-------|-----------------|----------------------|
| Blocks atlas | opaque terrain layer | translucent terrain layer |
| Items atlas | opaque item layer | translucent item layer |
| Particles atlas | opaque particle layer | translucent particle layer |

- **Postconditions:** opaque sprites draw with the opaque particle pipeline and translucent sprites
  draw with the translucent particle pipeline (including order-independent transparency stages when
  enabled).

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: `CPTC-EXP-007`.

### CPTC-REN-003: Billboard orientation, roll, and culling

- **Observer:** a player rotating the camera around active particles.
- **Inputs:** camera position and rotation quaternion; view frustum; particle interpolated position
  `lerp(pt, prev_pos, pos)`; facing mode; roll angle `roll` and previous roll `prev_roll`.
- **Behavior:**
  1. Before extracting a single-quad particle, test the point `(x, y, z)` against the view frustum.
     Skip extraction when outside the frustum.
  2. Compute camera-relative offset `lerp(pt, prev_pos, pos) − camera_pos`.
  3. Set billboard rotation from the facing mode:
     - full-camera-facing mode (default): copy the full camera rotation quaternion.
     - upright Y-axis-facing mode: quaternion `(0, camera.rot.y, 0, camera.rot.w)` (faces camera
       around Y only).
  4. If `roll != 0`, multiply rotation around local Z by `lerp(pt, prev_roll, roll)`.
- **Postconditions:** standard particles always face the viewer; upright Y-axis-facing particles
  stay vertical.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: `CPTC-EXP-007`.

### CPTC-REN-004: Lighting (world light, unloaded default, and emission)

- **Observer:** a player viewing particles in daylight, dark caves, or unloaded chunks.
- **Inputs:** world block and sky light at `floor(x), floor(y), floor(z)`; chunk presence; particle
  type emission curve.
- **Behavior:**
  1. Default lighting queries `block_pos = floor(x, y, z)`.
  2. If the chunk at `block_pos` is loaded, return packed `(block_light << 4) | (sky_light << 20)`.
  3. If the chunk is not loaded, return `0xF00000` (decimal `15728640`: block light `0`, sky light
     `15`).
  4. Fullbright particles return `0xF000F0` (decimal `15728880`: block light `15`, sky light `15`).
  5. Emissive particles (such as `flame`, `soul_fire_flame`, and `copper_fire_flame`) apply smooth
     block emission over normalized age `(age + pt) / lifetime` on top of the sampled world light.
- **Postconditions:** terrain and smoke particles darken naturally inside caves while flames remain
  visible in total darkness.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: `CPTC-EXP-005`.

---

## 5. Particle status option and caps

### CPTC-CAP-001: Particle status option (`all`, `decreased`, `minimal`)

- **Observer:** a player changing the "Particles" video option.
- **Inputs:** user option (`all` = `0`, `decreased` = `1`, `minimal` = `2`); `always_show` flag;
  client random generator.
- **Behavior:** calculate effective spawn status for non-override particles in order:
  1. Start with the configured option value.
  2. If `always_show` is true, status is `minimal`, and a uniform integer draw in `[0, 10)` equals
     `0` (10% chance), promote effective status to `decreased`.
  3. If effective status is `decreased` and a uniform integer draw in `[0, 3)` equals `0` (33.3%
     chance), demote effective status to `minimal`.
  4. Drop the spawn if the final effective status is `minimal` (`CPTC-NET-003`).
- **Postconditions:**
  - `all`: 100% of in-range non-override spawns pass.
  - `decreased`: 2/3 (66.7%) pass.
  - `minimal` with `always_show == false`: 0% pass.
  - `minimal` with `always_show == true`: `1/10 × 2/3 = 1/15` (6.67%) pass.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: `CPTC-EXP-002`.

### CPTC-CAP-002: Per-group cap (`16384`) and reservoir admission

- **Observer:** a player witnessing dense particle bursts.
- **Inputs:** current count `n` in the target particle group; client random generator; optional
  per-type cap key.
- **Behavior:**
  1. Each particle group has a hard cap of `16384` active particles.
  2. When `n >= 16384`, reject the new particle.
  3. When `12288 <= n < 16384` (the last `4096` slots), compute `f = (16384 − n) / 4096.0`.
     Reject the new particle if a uniform draw in `[0, 1)` is `>= f × f`; otherwise admit it.
  4. When `n < 12288`, always admit the new particle.
  5. If a particle carries a per-type cap key, reject it before queuing when the active count for
     that key is already at or above its configured maximum. Increment the count on queue add and
     decrement by `1` on rejection at group admission or on removal after death.
- **Postconditions:** no particle group exceeds `16384` active particles, and density saturates
  smoothly above `12288`.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: `CPTC-EXP-006`.

---

## 6. Known vanilla quirks

- **CPTCQ-001: Double promotion-demotion for `always_show` under `minimal`.** In `CPTC-CAP-001`,
  `always_show` promotes `minimal` to `decreased` with probability `1/10`, and step 3 immediately
  re-rolls `decreased` to `minimal` with probability `1/3`, giving an effective pass rate of `1/15`
  instead of `1/10`. **Observer:** a player testing `minimal` particles with `always_show = true`.
  **Decision:** none yet (tracked in section 9). **Bug reference:** none.

---

## 7. Intentional deviations

None.

---

## 8. Experiments

All experiments below require a live client and/or server of the version in
`assets/minecraft/version.json`.

- **CPTC-EXP-001** (`level_particles` wire format and randomization):
  1. Capture `level_particles` (`49`) packets sent by `/particle` with `count = 0` and `count = 20`
     plus alternate randomization modes.
  2. Confirm all 14 wire fields in `CPTC-NET-001` decode cleanly and match observed spread/velocity
     patterns in `CPTC-NET-002`.
- **CPTC-EXP-002** (distance limit and particle status):
  1. Spawn non-override and override-limiter particles at `31`, `32`, and `33` blocks from the
     camera; confirm non-override drops past `32.0` blocks while override still appears.
  2. Repeat spawns of 300 particles under `all`, `decreased`, and `minimal` (with `always_show`
     false and true) and confirm accepted counts cluster near 100%, 66.7%, 0%, and 6.7%.
- **CPTC-EXP-003** (definitions, physics, and collision):
  1. Load a resource pack altering `assets/minecraft/particles/smoke.json` sprite order and confirm
     frames animate in the new order.
  2. Reload resource packs while particles are active and confirm active particles clear.
  3. Spawn falling terrain particles above stone and confirm gravity fall, landing stop, and
     expiration at lifetime.
- **CPTC-EXP-004** (block breaking and digging particles):
  1. Break a grass block in survival and confirm ~64 green-tinted quarter-tile fragments burst out.
  2. Hold attack on stone without breaking and confirm one smaller fragment spawns `0.1` blocks
     outside the targeted face each tick.
  3. Send `/particle minecraft:block_crumble` and `/particle minecraft:dust_pillar` with stone and
     confirm zero velocity vs vertical burst behavior.
- **CPTC-EXP-005** (lighting):
  1. Inside an unlit enclosed cave, spawn `block` (stone) and `flame` particles.
  2. Confirm stone fragments are dark while flames glow brightly.
- **CPTC-EXP-006** (per-group cap):
  1. Spawn 20,000 non-expiring single-quad particles in one tick (or rapid burst) and inspect the
     debug particle counter (`SQ` / `T`).
  2. Confirm the single-quad group count never exceeds `16384`.
- **CPTC-EXP-007** (render order, quad layers, and billboard orientation):
  1. Spawn an opaque block break fragment, a translucent particle, and an elder-guardian effect
     overlapping the camera view; confirm translucent draws cleanly over opaque and group order is
     stable across frames.
  2. Pitch the camera sharply up and down around a full-camera-facing particle and an upright
     Y-axis-facing particle; confirm the first tilts with pitch while the second stays vertical.

---

## 9. Unresolved

1. **CPTC-U1: `CPTCQ-001` quirk decision.** Decide whether to keep the `1/15` effective spawn rate
   under `minimal` + `always_show` for exact vanilla parity or document a `1/10` deviation.
2. **CPTC-U2: Live client verification.** None of `CPTC-EXP-001` through `CPTC-EXP-007` has run on a
   live client of the version in `assets/minecraft/version.json` yet; packet/registry IDs are
   `black_box_confirmed`, and all behavioral rules remain `source_suggested`.
3. **CPTC-U3: Individual particle type overrides.** Specific physics/colour/lifetime constants for
   all 128 particle types beyond terrain/block variants and base defaults are not enumerated here;
   add tables as implementation issues require them.
