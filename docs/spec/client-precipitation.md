# Client precipitation and lightning rendering: behavioural specification

Version: see `assets/minecraft/version.json`.

This document specifies how the client selects precipitation per column, stops precipitation under
roofs, builds and draws rain and snow curtains, spawns ground splash particles, plays local rain
ambient sounds, renders lightning bolt geometry, applies lightning sky flashes, and triggers
thunder and impact sounds. It does not prescribe a rendering architecture.

## 0. Conventions

### 0.1 Terms

- **Precipitation kind**: one of `none`, `rain` or `snow`.
- **Rain level**, **thunder level**: the two per-dimension float values in `[0, 1]` that the
  server sends with `minecraft:game_event`. `weather-cycles.md` defines their server progression.
- **Partial tick**: the fraction in `[0, 1)` between the previous client tick and the current
  client tick.
- **Intensity**: the interpolated rain level at the partial tick, `lerp(pt, prev_rain, curr_rain)`.
- **Weather radius**: the client option `weatherRadius`, an integer from `3` to `10` with default
  `10`.
- **Motion-blocking heightmap**: `MOTION_BLOCKING`, as `heightmap.md` HM-001 and HM-002 define it.
- **Effective sky flash time**: `0` when the client option `hideLightningFlash` is true; otherwise
  the integer sky flash countdown of the client dimension.
- **Column**: a vertical block column at integer coordinates `(x, z)`.

### 0.2 Related specifications

- `environment-attributes.md` ENVA-LAYER-005 and ENVA-LAYER-006 define how weather levels and
  lightning flashes alter sky color and sky light factor.
- `command-weather.md` CMD-W-003 states the tick ramp of rain strength and thunder strength.
- `weather-cycles.md` states the server weather cycle, lightning strike selection, and packets.
- Cross-reference note: client time and weather sky/HUD behavior are specified separately outside
  this document once that sibling specification merges into the main branch.

### 0.3 Provenance and ID prefixes

The provenance labels of `registry.md`, section 0.3, apply. The rule kinds of `README.md`, section
"Semantics, not accidents", apply.

| Prefix | Subject |
|--------|---------|
| `PREC-SEL` | column precipitation selection and height adjustment |
| `PREC-COV` | heightmap cover and roof cutoff |
| `PREC-CUR` | rain and snow curtain geometry, textures, UV animation, and alpha |
| `PREC-PRT` | ground splash and smoke particles |
| `PREC-SND` | local rain ambient sounds |
| `PREC-LTN` | lightning bolt geometry, flash timing, and thunder sounds |
| `PREC-EXP` | planned black-box experiments |

### 0.4 Assets and registry IDs

The registry IDs in this table come from `assets/mcrs/reports/registries.json`; the texture
dimensions come from the client resource pack.

| Kind | Identifier | Protocol ID / detail |
|------|------------|----------------------|
| Texture | `textures/environment/rain.png` | 64 × 256 pixels |
| Texture | `textures/environment/snow.png` | 64 × 256 pixels |
| Particle | `minecraft:rain` | 71 |
| Particle | `minecraft:smoke` | 72 |
| Sound | `minecraft:weather.rain` | 1225 |
| Sound | `minecraft:weather.rain.above` | 1226 |
| Sound | `minecraft:entity.lightning_bolt.impact` | 662 |
| Sound | `minecraft:entity.lightning_bolt.thunder` | 663 |
| Entity | `minecraft:lightning_bolt` | 80 |

---

## 1. Column precipitation selection

### PREC-SEL-001: Biome precipitation gate

- **Observer:** a player who watches rain, snow, or dry sky in a biome.
- **Inputs:** a block position `(x, y, z)`, the biome at that position, and the dimension sea
  level.
- **Behavior:**
  1. If the chunk that contains `(x, z)` is not loaded on the client, the result is `none`.
  2. If the biome has `has_precipitation` equal to false, the result is `none`.
  3. Otherwise compute the height-adjusted temperature `T` (PREC-SEL-002).
  4. If `T < 0.15`, the result is `snow`.
  5. Otherwise (`T >= 0.15`), the result is `rain`.
- **Postconditions:** deserts, savannas, and other biomes with `has_precipitation: false` produce
  no curtain, no splash particle, and no local rain sound.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: PREC-EXP-001.

### PREC-SEL-002: Height-adjusted temperature

- **Observer:** a player who climbs a mountain biome during precipitation.
- **Inputs:** a block position `(x, y, z)`, the biome base temperature, the biome temperature
  modifier (`none` or `frozen`), and the dimension sea level `sea_level`.
- **Behavior:**
  1. Start with `base_temp` equal to the biome base temperature.
  2. If the temperature modifier is `frozen`, evaluate the frozen noise patch adjustment at
     `(x, z)`: when the combined patch value (`noise_large(0.05x, 0.05z) * 7.0 + noise_info(0.2x,
     0.2z)`) is less than `0.3` and the small variation noise `noise_info(0.09x, 0.09z)` is less
     than `0.8`, replace `base_temp` with `0.2`.
  3. Let `snow_level = sea_level + 17`.
  4. If `y > snow_level`, compute `v = noise_temp(x / 8.0, z / 8.0) * 8.0` and return
     `base_temp - (v + y - snow_level) * 0.05 / 40.0`.
  5. Otherwise return `base_temp`.
- **Postconditions:** higher altitude lowers temperature above `sea_level + 17` and shifts rain
  columns to snow once `T` drops below `0.15`.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: PREC-EXP-001.

### PREC-SEL-003: Query height differs between curtains and particles

- **Observer:** a player near the rain-snow elevation boundary.
- **Inputs:** camera block Y `cam_by` and column `MOTION_BLOCKING` heightmap value `h`.
- **Behavior:**
  1. Curtain selection queries PREC-SEL-001 at `(x, cam_by, z)`.
  2. Ground particle selection (PREC-PRT-001) queries PREC-SEL-001 at `(x, h, z)`.
- **Postconditions:** a column whose camera altitude is above the snow line while its ground lies
  below the snow line can display falling snow curtains alongside rain splashes on the ground.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: PREC-EXP-001.

---

## 2. Cover and heightmap cutoff

### PREC-COV-001: Column scan bounds and roof cutoff

- **Observer:** a player under a roof, tree canopy, or open sky during rain or snow.
- **Inputs:** camera position `(cam_x, cam_y, cam_z)`, weather radius `r`, and `MOTION_BLOCKING`
  heightmap values.
- **Behavior:**
  1. Let `cam_bx = floor(cam_x)`, `cam_by = floor(cam_y)`, and `cam_bz = floor(cam_z)`.
  2. Visit each column `(x, z)` with `cam_bx - r <= x <= cam_bx + r` and
     `cam_bz - r <= z <= cam_bz + r`.
  3. Let `h` be the `MOTION_BLOCKING` heightmap value of column `(x, z)`.
  4. Let `y0 = max(cam_by - r, h)` and `y1 = max(cam_by + r, h)`.
  5. If `y1 == y0`, emit no curtain for column `(x, z)`.
- **Postconditions:** precipitation stops at the top of the highest motion-blocking block or fluid
  block in each column, including leaves. No curtain draws strictly below `h`.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: PREC-EXP-002.

### PREC-COV-002: Column light sampling

- **Observer:** a player who inspects brightness of rain or snow near light sources or shadows.
- **Inputs:** column `(x, z)`, camera block Y `cam_by`, heightmap value `h`, and precipitation
  kind.
- **Behavior:**
  1. Sample block light and sky light at `(x, max(cam_by, h), z)`.
  2. For a `rain` column, use those sampled block and sky light values directly.
  3. For a `snow` column, replace each 4-bit component `c` with `floor((c * 3 + 15) / 4)`.
- **Postconditions:** snow curtains stay visibly brighter than rain curtains at low light levels.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: PREC-EXP-002.

---

## 3. Rain and snow curtain rendering

### PREC-CUR-001: Intensity gate and draw order

- **Observer:** a player watching weather start or stop.
- **Inputs:** intensity `I = lerp(partial_tick, prev_rain_level, curr_rain_level)`.
- **Behavior:**
  1. If `I <= 0.0`, draw no rain or snow curtain.
  2. Draw all `rain` columns using `textures/environment/rain.png`.
  3. Draw all `snow` columns using `textures/environment/snow.png`.
  4. Use translucent alpha blending (`src_alpha`, `one_minus_src_alpha`), no backface culling,
     reverse-Z depth compare `greater_than_or_equal`, and depth write disabled.
- **Postconditions:** rain curtains render before snow curtains, and depth testing hides curtains
  behind opaque terrain.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: PREC-EXP-003.

### PREC-CUR-002: Camera-relative quad geometry

- **Observer:** a player who rotates or moves the camera inside rain or snow.
- **Inputs:** column `(x, z)`, vertical span `[y0, y1]`, camera position `(cam_x, cam_y, cam_z)`.
- **Behavior:**
  1. Compute column center relative to camera: `rel_x = x + 0.5 - cam_x` and
     `rel_z = z + 0.5 - cam_z`.
  2. Compute offset from camera block: `dx = x - floor(cam_x)` and `dz = z - floor(cam_z)`.
  3. Compute perpendicular unit tangent `(tx, tz) = (-dz / sqrt(dx^2 + dz^2), dx / sqrt(dx^2 + dz^2))`
     and half-width `(hx, hz) = (tx / 2.0, tz / 2.0)`.
  4. Build one vertical quad with corners `(rel_x - hx, y1 - cam_y, rel_z - hz)`,
     `(rel_x + hx, y1 - cam_y, rel_z + hz)`, `(rel_x + hx, y0 - cam_y, rel_z + hz)`, and
     `(rel_x - hx, y0 - cam_y, rel_z - hz)`.
  5. Assign texture coordinates `(u0, v0)`, `(u1, v0)`, `(u1, v1)`, `(u0, v1)` in that same vertex
     order, where `u0 = u_offset`, `u1 = u_offset + 1.0`, `v0 = y0 * 0.25 + v_offset`, and
     `v1 = y1 * 0.25 + v_offset`.
- **Postconditions:** each column faces the camera horizontally across a unit-wide vertical strip
  and scales vertically at 4 blocks per texture tile.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: PREC-EXP-003.

### PREC-CUR-003: Column seed and UV scrolling

- **Observer:** a player watching falling rain streaks and drifting snow flakes.
- **Inputs:** column `(x, z)`, client game time `t`, and partial tick `pt`.
- **Behavior:**
  1. Seed a per-column pseudorandom generator with
     `(x * x * 3121 + x * 45238971) ^ (z * z * 418711 + z * 13761)`.
  2. For a `rain` column:
     - Let `wrapped_t = t & 131071`.
     - Let `tick_offset = (x * x * 3121 + x * 45238971 + z * z * 418711 + z * 13761) & 0xFF`.
     - Let `speed = 3.0 + rand_float()`, where `rand_float()` is uniform in `[0, 1)`.
     - Set `u_offset = 0.0`.
     - Set `v_offset = (-(wrapped_t + tick_offset + pt) / 32.0 * speed) % 32.0`.
  3. For a `snow` column:
     - Let `time = (t & 131071) + pt`.
     - Draw `u_rand = rand_double()`, `u_gauss = rand_gaussian()`, `v_rand = rand_double()`, and
       `v_gauss = rand_gaussian()` in that order.
     - Set `u_offset = u_rand + time * 0.01 * u_gauss`.
     - Set `v_offset = -(((t & 511) + pt) / 512.0) + v_rand + time * v_gauss * 0.001`.
- **Postconditions:** adjacent columns scroll at distinct phases and speeds. Rain streaks fall
  straight down; snow flakes drift horizontally and descend more slowly.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: PREC-EXP-003.

### PREC-CUR-004: Distance fade and intensity alpha scaling

- **Observer:** a player looking through near and distant precipitation columns as weather builds.
- **Inputs:** relative center `(rel_x, rel_z)`, weather radius `r`, intensity `I`, and precipitation
  kind.
- **Behavior:**
  1. Use white vertex RGB `(1.0, 1.0, 1.0)`.
  2. Let `max_alpha` equal `1.0` for `rain` and `0.8` for `snow`.
  3. Let `dist_sq = rel_x^2 + rel_z^2` and `r_sq = r^2`.
  4. Compute `alpha = lerp(min(dist_sq / r_sq, 1.0), max_alpha, 0.5) * I`.
- **Postconditions:** curtain opacity fades smoothly from `max_alpha * I` near the camera to
  `0.5 * I` at radius `r` (from `1.0 * I` to `0.5 * I` for `rain`, and from `0.8 * I` to `0.5 * I`
  for `snow`), and scales linearly with weather intensity.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: PREC-EXP-003.

---

## 4. Ground splash and smoke particles

### PREC-PRT-001: Particle spawn attempts per tick

- **Observer:** a player watching rain strike terrain, water, lava, magma, or campfires.
- **Inputs:** client game time `t`, camera position, weather radius `r`, current rain level `R`,
  and client particle option (`all`, `decreased` or `minimal`).
- **Behavior:**
  1. Run once per client tick only when the tick rate runs normally and `R > 0.0`.
  2. Let `diameter = 2 * r + 1` and `area = diameter * diameter`.
  3. Let `divisor = 2` when the particle option is `decreased`, and `1` otherwise.
  4. Let `attempts = floor(0.225 * area * R * R) / divisor`.
  5. Clear `last_target` to empty and seed a tick generator with `t * 312987231`.
  6. For each attempt:
     - Draw `ox` and `oz` uniformly from `[-r, r]`.
     - Let `hpos` be the `MOTION_BLOCKING` position at `(cam_bx + ox, cam_bz + oz)`.
     - Skip if `hpos.y <= min_y`, `hpos.y > cam_by + 10`, `hpos.y < cam_by - 10`, or
       PREC-SEL-001 at `hpos` is not `rain`.
     - Record `last_target = hpos - (0, 1, 0)` for sound placement (PREC-SND-001).
     - If the particle option is `minimal`, stop the attempt loop immediately without spawning a
       particle.
     - Draw `fx` and `fz` uniformly from `[0, 1)`.
     - Let `block_top` be the collision shape max Y of `last_target` at local `(fx, fz)`.
     - Let `fluid_top` be the fluid height of `last_target`.
     - Let `surface_y = max(block_top, fluid_top)`.
     - Choose `minecraft:smoke` when `last_target` contains lava fluid, is `minecraft:magma_block`,
       or is a lit campfire; otherwise choose `minecraft:rain`.
     - Spawn the particle at `(last_target.x + fx, last_target.y + surface_y, last_target.z + fz)`
       with initial velocity `(0, 0, 0)`.
- **Postconditions:** snow biomes emit no rain splash particles. Particle count scales with the
  square of `R` and the area of the weather square.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: PREC-EXP-004.

### PREC-PRT-002: `minecraft:rain` splash particle physics

- **Observer:** a player who watches individual rain droplets bounce on solid ground or water.
- **Inputs:** newly spawned `minecraft:rain` particle.
- **Behavior:**
  1. On spawn, set velocity to `(0.0, rand_float() * 0.2 + 0.1, 0.0)`, gravity to `0.06`, and
     lifetime to `floor(8.0 / (rand_float() * 0.8 + 0.2))` ticks.
  2. Each tick, decrement lifetime; remove the particle when lifetime reaches `0` or less.
  3. Subtract `0.06` from vertical velocity, move by velocity, and multiply all velocity axes by
     `0.98`.
  4. When on the ground, remove the particle with probability `0.5`, and multiply horizontal
     velocity axes by `0.7`.
  5. If the particle position lies below the block collision max Y or fluid height of its block
     cell (when that height is greater than `0`), remove the particle.
- **Postconditions:** splashes bounce briefly above the hit surface and vanish promptly on contact.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: PREC-EXP-004.

---

## 5. Local rain ambient sounds

### PREC-SND-001: Ambient rain sound trigger

- **Observer:** a player outdoors or beneath a roof during rain.
- **Inputs:** `last_target` from PREC-PRT-001 (cleared at the start of each PREC-PRT-001 run),
  camera block position `(cam_bx, cam_by, cam_bz)`, the client `rain_sound_timer` counter
  (initialized to `0` when the client dimension loads), and the same tick generator used by
  PREC-PRT-001.
- **Behavior:**
  1. Run immediately after the PREC-PRT-001 loop when `last_target` exists.
  2. Draw `roll` uniformly from `{0, 1, 2}`.
  3. Compare `roll < rain_sound_timer`, then increment `rain_sound_timer` by `1`.
  4. If the comparison is false, play no sound this tick.
  5. If true, reset `rain_sound_timer` to `0` and play one local sound at `last_target` in category
     `weather` with no distance delay:
     - When `last_target.y > cam_by + 1` and `MOTION_BLOCKING(cam_bx, cam_bz) > cam_by`, play
       `minecraft:weather.rain.above` at volume `0.1` and pitch `0.5`.
     - Otherwise play `minecraft:weather.rain` at volume `0.2` and pitch `1.0`.
- **Postconditions:** players under roofs hear the muffled `minecraft:weather.rain.above` sound
  only when `last_target.y > cam_by + 1` and `MOTION_BLOCKING(cam_bx, cam_bz) > cam_by`; otherwise
  they hear `minecraft:weather.rain`. Sound position always lies within the horizontal square
  `[-r, r] × [-r, r]` around the camera block (horizontal distance up to `r * sqrt(2)`) and at
  vertical block Y in `[cam_by - 11, cam_by + 9]`.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: PREC-EXP-005.

---

## 6. Lightning bolt rendering, sky flash, and sounds

### PREC-LTN-001: Entity visibility and seed progression

- **Observer:** a player watching a lightning strike and its flicker flashes.
- **Inputs:** a `minecraft:lightning_bolt` entity received from the server.
- **Behavior:**
  1. On spawn, initialize `life = 2`, a 64-bit random `seed`, and `flashes = rand_int(0..=2) + 1`
     (1 to 3 additional flashes).
  2. Each client tick, decrement `life` by `1`.
  3. When `life < 0`:
     - If `flashes == 0`, discard the bolt entity on the client.
     - Otherwise, if `life < -rand_int(0..=9)`, decrement `flashes`, set `life = 1`, and assign a
       new random 64-bit `seed`.
  4. Ignore frustum culling. Render when squared distance from the camera is less than
     `(64.0 * view_scale)^2`.
- **Postconditions:** each bolt flickers 2 to 4 times total and shifts branch geometry on each new
  flash.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: PREC-EXP-006.

### PREC-LTN-002: Segmented quad geometry and color

- **Observer:** a player inspecting the shape, branches, glow, and color of a lightning bolt.
- **Inputs:** bolt `seed` and entity world position.
- **Behavior:**
  1. Generate 8 base offsets `(x_off[s], z_off[s])` for segment indices `s = 7` down to `0`: start
     at `(0, 0)` and add `rand_int(-5..=5)` to both axes after storing each entry. Let
     `(final_x, final_z)` be the final accumulated offset after `s = 0`.
  2. Render 4 concentric layers (`layer` `0` to `3`). At the start of each layer, re-seed the
     generator with `seed` and render 3 branches (`branch` `0` to `2`):
     - For `branch == 0` (trunk), iterate `s` from `7` down to `0`; each step shifts the start
       `(sx, sz)` by `rand_int(-5..=5)` on both axes.
     - For `branch` `1` and `2` (side branches), iterate `s` from `7 - branch` down to
       `7 - branch - 2` (3 segments); each step shifts the start `(sx, sz)` by
       `rand_int(-15..=15)` on both axes.
     - Initialize `(sx, sz)` of each branch to `(x_off[start_s] - final_x, z_off[start_s] - final_z)`.
  3. Let `base_r = 0.1 + layer * 0.2`. For the trunk, set
     `top_r = base_r * (s * 0.1 + 1.0)` and `bot_r = base_r * ((s - 1) * 0.1 + 1.0)`. For side
     branches, set `top_r = bot_r = base_r`.
  4. For each segment `s`, emit 4 side quads forming a square tube from height `s * 16` (using
     `(sx, sz)` and `bot_r`) to `(s + 1) * 16` (using previous `(ex, ez)` and `top_r`).
  5. Color every vertex RGBA `(0.45, 0.45, 0.5, 0.3)` and draw with additive blending
     (`src_alpha`, `one`).
- **Postconditions:** the bolt spans 128 blocks vertically, tapers wider near the top, anchors its
  trunk base near the strike point, and glows additively over the scene.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: PREC-EXP-006.

### PREC-LTN-003: Sky flash duration and strength

- **Observer:** a player watching the sky brighten during a lightning strike.
- **Inputs:** bolt `life`, client `sky_flash_time`, and client option `hideLightningFlash`.
- **Behavior:**
  1. Each client tick, after processing bolt lifetime updates (PREC-LTN-001), if `life >= 0`, set
     `sky_flash_time = 2`.
  2. Each client tick, if `sky_flash_time > 0`, decrement `sky_flash_time` by `1`.
  3. When `hideLightningFlash` is true, the effective sky flash time is `0`.
  4. When the effective sky flash time is greater than `0`, apply `environment-attributes.md`
     ENVA-LAYER-006 (`visual/sky_color` blended `0.22` toward `(0.8, 0.8, 1.0)`, and
     `visual/sky_light_factor` set to `1.0`).
- **Postconditions:** each bolt flash briefly lights the sky unless the player disables lightning
  flashes in accessibility options.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: PREC-EXP-006.

### PREC-LTN-004: Thunder and impact sounds

- **Observer:** a player who listens to a lightning strike at close or long range.
- **Inputs:** bolt `life`, bolt silent flag, and bolt position `(x, y, z)`.
- **Behavior:**
  1. On the client tick where `life == 2` (checked before PREC-LTN-001 step 2 decrements `life` on
     that same tick) and the bolt is not silent, play two local sounds at `(x, y, z)` in category
     `weather` with no distance delay:
     - `minecraft:entity.lightning_bolt.thunder`: volume `10000.0`, pitch
       `0.8 + rand_float() * 0.2`.
     - `minecraft:entity.lightning_bolt.impact`: volume `2.0`, pitch
       `0.5 + rand_float() * 0.2`.
  2. Linear attenuation range is `max(volume, 1.0) * attenuation_distance` blocks, where the
     default `attenuation_distance` is `16`.
- **Postconditions:** with the default attenuation distance, thunder is audible up to `160000`
  blocks and impact is audible up to `32` blocks.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: PREC-EXP-006.

---

## 7. Experiments

- **PREC-EXP-001:** Set weather to rain in a desert, a plains biome, and a tall mountain biome.
  Record precipitation kind above and below `sea_level + 17` and near the rain-snow boundary.
  Confirm dry biomes show no rain, elevation shifts rain to snow, and camera-altitude queries
  differ from ground queries.
- **PREC-EXP-002:** Place a stone roof and a leaf canopy above a player during rain and snow.
  Capture screenshots from inside and outside the shelter. Confirm curtains stop at `MOTION_BLOCKING`
  and snow curtains appear brighter than rain curtains at low block light.
- **PREC-EXP-003:** Record frames during rain and snow at `weatherRadius` values `3` and `10` and
  at partial rain levels (`0.25`, `0.5`, `1.0`). Confirm curtain radius, alpha fade, draw order,
  texture tiling, and scrolling phase match PREC-CUR-001 through PREC-CUR-004.
- **PREC-EXP-004:** Run rain over stone, water, lava, magma block, and lit campfire across particle
  settings `all`, `decreased`, and `minimal`. Verify splash count scaling, smoke substitution, and
  `minimal` producing zero particles while keeping sound triggers.
- **PREC-EXP-005:** Listen for weather sound events outdoors and under roofs of varying heights
  during rain. Confirm `minecraft:weather.rain.above` plays at volume `0.1` pitch `0.5` only when
  both `last_target.y > cam_by + 1` and `MOTION_BLOCKING(cam_bx, cam_bz) > cam_by`, and confirm
  `minecraft:weather.rain` plays at volume `0.2` pitch `1.0` otherwise.
- **PREC-EXP-006:** Summon `minecraft:lightning_bolt` at distances `10`, `40`, and `200` blocks with
  `hideLightningFlash` both off and on. Record flash count, sky brightness change, thunder and
  impact sound events, and visual culling behavior.

---

## 8. Unresolved

- **U1.** The exact `attenuation_distance` overrides for `minecraft:entity.lightning_bolt.thunder`
  and `minecraft:entity.lightning_bolt.impact` live in the downloaded client `sounds.json`, which
  is not present in the server artifact tree. PREC-LTN-004 states the default value `16`.
- **U2.** When a column sits directly at the camera block (`dx == 0` and `dz == 0`), dividing by
  `sqrt(dx^2 + dz^2)` produces zero in the denominator. Confirm how the vanilla client handles
  that single column visually before deciding whether to skip or clamp it.
- **U3.** The exact pseudorandom noise lattice definitions for `noise_temp`, `noise_info`, and
  `noise_large` in PREC-SEL-002 are not yet written into a standalone noise specification.
