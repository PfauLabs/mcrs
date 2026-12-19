# Camera medium fog in the client: behavioural specification

| Field | Value |
|-------|-------|
| Version | see `assets/minecraft/version.json` |

This document states the fog that the client draws when the camera medium is water, lava or powder
snow. It also states the priority order among air, water, lava and powder snow. The document does
not prescribe an architecture.

## 0. Conventions

### 0.1 Terms

- **Tick**, **frame**, **partial tick** (`pt`), **camera**, **camera position** and **render
  distance** (`r`): as `client-fog.md`, section 0.1, defines them.
- **Attribute value** `A(name)`: the value in the frame of the environment attribute
  `minecraft:visual/<name>`, at the camera position (`environment-attributes.md`,
  ENVA-LAYER-007).
- **Camera medium**: air, water, lava or powder snow (CFOG-TYPE-001).
- **Camera entity**: the entity that the camera follows in the frame. Normally this entity is the
  local player. In Spectator mode, the player can attach the camera to another entity.
- **Fog parameters**: the seven values of a frame (`C`, `es`, `ee`, `rs`, `re`, `se`, `ce`) as
  `client-fog.md`, section 0.1, defines them. The distances are in blocks.
- **Underwater vision timer** (`tv`): an integer counter in `[0, 600]` that the client stores for
  the local player (CMFG-WATR-001).
- **Underwater vision factor** (`w`): a value in `[0, 1]` that derives from `tv` (CMFG-WATR-002).
- **Ramp** `ramp(d, s, e)` and `lerp(t, a, b)`: as `client-fog.md`, section 0.1, defines them.
- **Image value**: a channel of a colour in `[0, 1]`, as the client writes it into the image. The
  byte of the channel in a screenshot is `round(255 · c)`.
- `f32` is a 32-bit IEEE 754 value.

### 0.2 Provenance, confidence and observer

The labels of `registry.md`, section 0.3, apply. The kinds of rule are those of `README.md`,
section "Semantics, not accidents". The observer of each rule is a player who looks at the image,
or a screenshot of the image.

A parity test compares image values with a tolerance of `1/255`, and fog values with a tolerance
of `1e-4`.

### 0.3 Arithmetic

The fog parameters, the fog colour and `w` are `f32`. A colour channel of an attribute is its byte
divided by 255 (ENVA-TYPE-002). The fog mix is linear in the image values (CFOG-MIX-001).

### 0.4 ID prefixes

| Prefix | Subject |
|--------|---------|
| `CMFG-PRIO` | priority order of camera mediums and effect boundaries |
| `CMFG-WATR` | water fog and underwater vision adaptation |
| `CMFG-LAVA` | lava fog |
| `CMFG-SNOW` | powder snow fog |
| `CMFG-TEST` | parity tests |
| `CMFG-DEV` | intentional deviations |

### 0.5 Scope

In scope: the fog colour and the fog distances when the camera medium is water, lava or powder
snow; the priority order among all four mediums; the underwater vision adaptation of the local
player; and the Spectator and Fire Resistance variants.

Out of scope, one line for each:

- The fog when the camera medium is air (`client-fog.md`).
- The selection geometry of the camera medium (`client-fog.md`, CFOG-TYPE-001).
- The fog mix and the draws of terrain, entities, sky and clouds (`client-fog.md`, sections 5–8).
- The fog formulas of blindness, darkness and night vision (CMFG-PRIO-001 states only priority).
- The world darkness of a boss bar (`client-fog.md`, section 0.5).
- The underwater screen overlay texture (`client-camera.md`).

### 0.6 Artefacts cited

- The built-in data pack: `data/minecraft/worldgen/biome/swamp.json`,
  `data/minecraft/worldgen/biome/mangrove_swamp.json` and
  `data/minecraft/dimension_type/overworld.json`.
- `docs/spec/environment-attributes.md`, ENVA-TYPE-006 (default values of
  `visual/water_fog_color`, `visual/water_fog_start_distance` and
  `visual/water_fog_end_distance`).
- `docs/spec/client-fog.md` (CFOG-TYPE-001, CFOG-TIME-001, CFOG-COL-002, CFOG-MIX-001,
  CFOG-SKY-003).

---

## 1. Medium priority and effect boundaries

### CMFG-PRIO-001: Priority order of mediums and fog effects

- **Observer:** a player: which fog colour and which fog distances apply in a frame.
- **Inputs:** the camera medium from CFOG-TYPE-001; the camera entity and its status effects.
- **Behavior:**
  1. CFOG-TYPE-001 selects one camera medium for the frame: air, water, lava or powder snow. That
     selection runs once per frame and does not change here.
  2. For the base fog colour, the client selects the first source that matches in this order:
     1. lava (CMFG-LAVA-001);
     2. powder snow (CMFG-SNOW-001);
     3. water (CMFG-WATR-003);
     4. air (`client-fog.md`, CFOG-COL-001).
  3. For the fog distances `es`, `ee`, `se` and `ce`, the client selects the first rule that
     matches in this order:
     1. lava (CMFG-LAVA-002);
     2. powder snow (CMFG-SNOW-002);
     3. blindness, when the camera entity has the blindness effect (out of scope);
     4. darkness, when the camera entity has the darkness effect (out of scope);
     5. water (CMFG-WATR-004);
     6. air (`client-fog.md`, CFOG-ENV-001 and CFOG-TIME-001).
  4. After step 3, the client sets the render-distance fog `rs` and `re` from `MENU-DIST-001`,
     step 6, for every camera medium.
  5. Void darkness (CFOG-COL-002) applies to water and air. It does not apply to lava or powder
     snow.
  6. Night vision does not brighten water fog. The underwater vision factor `w` controls water
     brightness instead (CMFG-WATR-003). For air, lava and powder snow, night vision brightness is
     out of scope.
- **Postconditions:**
  - Lava and powder snow override blindness and darkness for both colour and distance.
  - Blindness and darkness override water for distance, but water still supplies the base fog
    colour.
  - Because `CFOG-MIX-001` computes `v = max(ramp(ds, es, ee), ramp(dc, rs, re))`, render-distance
    fog can still bound water fog when `ee > rs` (for example, at small `r`).
- **Edge cases:**
  - A camera entity that is not a living entity cannot have blindness, darkness, night vision or
    Fire Resistance, so those conditions are false.

Provenance: `source_suggested_black_box_confirmed` for medium selection among air, water, lava and
powder snow, and for lava and powder snow overriding blindness and darkness while water keeps its
blue tint with shortened distance; `source_suggested` for render-distance interaction at small `r`.
Kind: semantic. Confidence: high.

---

## 2. Water fog

### CMFG-WATR-001: Underwater vision timer

- **Observer:** a player: water fog grows brighter and reaches farther over time while the player
  stays submerged, and fades back after the player leaves water.
- **Inputs:** whether the local player's eye is in water; whether the local player is in Spectator
  mode; each client tick.
- **Behavior:**
  1. `tv` starts at `0` for a new local player instance.
  2. Once per client tick:
     - When the local player's eye is in water, let `step = 10` if the local player is in
       Spectator mode, else `step = 1`. Set `tv = clamp(tv + step, 0, 600)`.
     - Else, when `tv > 0`, set `tv = clamp(tv − 10, 0, 600)`.
  3. The client does not interpolate `tv` with `pt` between ticks.
- **Postconditions:**
  - In Survival, Creative or Adventure mode, `tv` rises from `0` to `600` in 600 ticks (30
    seconds at 20 ticks per second).
  - In Spectator mode, `tv` rises from `0` to `600` in 60 ticks (3 seconds).
  - When the local player's eye leaves water, `tv` drops from `600` to `0` in 60 ticks (3 seconds).
    It does not jump to `0` immediately.
  - If the player re-enters water before `tv` reaches `0`, adaptation resumes from the value of
    `tv` that remains.
- **Edge cases:**
  - `tv` tracks the local player's eye, not the camera position. In third-person view, the player
    eye can be in air while the camera is under water, or under water while the camera is in air.

Provenance: `source_suggested_black_box_confirmed` for dark initial entry, `+1`/tick rise plateauing
at `tv = 600` (`(35.7, 36.5, 207.6)` flat from `27.1 s` to `34.6 s`), Spectator `+10`/tick entry
plateauing at `3.08 s` (`(28.1, 28.5, 242.1)`), and `-10`/tick exit decay returning to baseline at
`3.0 s` (`(11.2, 11.8, 56.6)` at `3.0 s` and `3.5 s`). Kind: semantic. Confidence: high.

### CMFG-WATR-002: Underwater vision factor

- **Observer:** a player: the rate at which water fog clears and brightens over the 600-tick timer.
- **Inputs:** whether the local player's eye is in water; `tv`.
- **Behavior:** in `f32`:
  1. When the local player's eye is not in water, `w = 0`. Stop.
  2. When `tv ≥ 600`, `w = 1`. Stop.
  3. Let `a = clamp(tv / 100, 0, 1)`.
  4. When `tv < 100`, let `b = 0`. Else let `b = clamp((tv − 100) / 500, 0, 1)`.
  5. `w = a · 0.6 + b · (1 − 0.6)`.
- **Postconditions:**
  - During ticks `0` to `100` (the first 5 seconds), `w` increases linearly from `0` to `0.6`.
  - During ticks `100` to `600` (the next 25 seconds), `w` increases linearly from `0.6` to `1`.
  - When the local player's eye leaves water, `w` becomes `0` immediately even while `tv > 0`.
  - If the player's eye re-enters water before `tv` drops to `0`, `w` jumps back to the curve
    value at the current `tv`.
  - In `f32`, `1 − 0.6` is `0.39999998`.

Provenance: `source_suggested_black_box_confirmed` for faster brightening before `tv = 100` and
the piecewise knee at `tv = 100` (in Spectator `+10`/tick, sharp knee at `0.54 s` =
`(17.2, 17.2, 172.6)` followed by linear ramp to `(28.1, 28.5, 242.1)` at `3.08 s`).
Kind: semantic. Confidence: high.

### CMFG-WATR-003: Water fog colour

- **Observer:** a player: the colour of water fog and of the clear image under water.
- **Inputs:** `A(water_fog_color)` = `W0`; the camera entity; `w`; the void darkness inputs of
  CFOG-COL-002.
- **Behavior:** in `f32`:
  1. Start with `(r, g, b) = W0`.
  2. Apply void darkness as CFOG-COL-002 steps 1 to 3 state: multiply each channel by `(1 − a)²`
     when `a > 0`.
  3. Let `brighten = w` when the camera entity is the local player. Else let `brighten = 1`.
  4. Let `m = max(r, g, b)`. When `m > 0`, let `s = 1 / m`, and replace each channel `c` with
     `lerp(brighten, c, c · s)`. (CMFG-DEV-001 records the difference from the reference guard.)
  5. The alpha of `C` is `1`.
- **Postconditions:**
  - When `m > 0` and `brighten = 1`, the brightest channel of `C` is `1`.
  - Because void darkness scales all three channels by the same positive factor when `y > min_y`,
    full adaptation (`brighten = 1`) cancels void darkness above `min_y`. At `y ≤ min_y`, all
    channels are `0`, so `C` is black `(0, 0, 0)`.
  - When the camera follows an entity other than the local player, water fog uses full brightness
    (`brighten = 1`).
  - The default `visual/water_fog_color` is `#050533` (`ENVA-TYPE-006`). Biomes override it via
    data pack attributes (for example, `#232317` in `data/minecraft/worldgen/biome/swamp.json` and
    `#4d7a60` in `data/minecraft/worldgen/biome/mangrove_swamp.json`).

Provenance: `source_suggested_black_box_confirmed` for the default and example biome colours
(`ENVA-TYPE-006`, `swamp.json`, `mangrove_swamp.json`), brightening from dark navy to bright blue,
swamp water fog turning yellow-olive (`(157, 166, 127)`), underwater brightening at `y = −50`
in a non-flat world (`(10, 10, 15) → (14, 14, 38)` over 31 s), and non-local-player camera subjects
showing immediate full brightness (`(28.2, 44.3, 166.1)` at `t = 0.18 s` vs `(11.3, 11.8, 60.4)`
local); `source_suggested` for exact `(1 − a)²` cancellation at `y ≤ min_y` (a flat-world capture
at `eye_y = −64.0` remained blue `(13.5, 13.8, 97.9)`). Kind: semantic. Confidence: high for
colours, brightening and other-entity cameras, medium for `y ≤ min_y` void cancellation.

### CMFG-WATR-004: Water fog distances

- **Observer:** a player: how far the player sees under water.
- **Inputs:** `A(water_fog_start_distance)` = `Ws`; `A(water_fog_end_distance)` = `We`; the
  camera entity; `w`; the eye `y` and `min_y` for the sky occluder.
- **Behavior:** in `f32`:
  1. `es = Ws`.
  2. When the camera entity is the local player, `ee = We · max(0.25, w)`. Else `ee = We`.
  3. `se = ee`.
  4. `ce = ee`.
  5. When the skybox is `overworld`, `A(has_sky_occluder)` is true and the eye `y` is at or above
     `min_y`, the sky occluder of CFOG-SKY-003 uses `(a0, a1) = (40, 20)` degrees.
- **Postconditions:**
  - The minimum floor on the end-distance factor is `0.25` (25% of `We`). Thus `w` raises `ee`
    only after `w > 0.25`, which occurs at `tv = 42` (`w = 0.252`).
  - `es` does not scale with `w`. With the default `Ws = −8` (`ENVA-TYPE-006`), water fog is
    already above `0` at distance `0` (for example, `0.25` at `ds = 0` when `ee = 24`).
  - The default `We` is `96` (`ENVA-TYPE-006`). Biomes can scale it (for example, `multiply` by
    `0.85` in `data/minecraft/worldgen/biome/swamp.json` and
    `data/minecraft/worldgen/biome/mangrove_swamp.json`, giving `We = 81.6`).
  - In `data/minecraft/dimension_type/overworld.json`, `has_sky_occluder` is `true`, so above
    `min_y` under water the sky occluder fades from `40°` to `20°` elevation. Below `min_y`, the
    angles `(15, 10)` of CFOG-SKY-003 take priority.
  - When the camera follows an entity other than the local player, `ee = We` immediately with no
    adaptation.

Provenance: `source_suggested_black_box_confirmed` for the default distances, swamp multiplier
(`ENVA-TYPE-006`, `data/minecraft/worldgen/biome/swamp.json`,
`data/minecraft/worldgen/biome/mangrove_swamp.json`,
`data/minecraft/dimension_type/overworld.json`), the `0.25` floor (white wall at `d = 25` stays
flat until `t ≈ 2.26 s`, then jumps `16.6 → 53.9` once `ee > 25`), and the underwater sky occluder
angles `(40°, 20°)` (pitch sweep drops steadily from `−40°` `(50.5, 80.3, 191.0)` to `−20°`
`(35.5, 56.7, 202.9)`). Kind: semantic. Confidence: high.

---

## 3. Lava fog

### CMFG-LAVA-001: Lava fog colour

- **Observer:** a player: the orange-red colour of lava fog.
- **Inputs:** camera medium lava.
- **Behavior:**
  1. The base colour is the constant `#991900`: bytes `(153, 25, 0)`, which are `f32` values
     `(0.6, 0.09803922, 0)`.
  2. Void darkness (CFOG-COL-002) does not apply.
  3. The alpha of `C` is `1`.
- **Postconditions:**
  - Time of day, biome and weather do not change the lava fog colour.

Provenance: `source_suggested_black_box_confirmed` (`#991900`, bytes `(153, 25, 0)`, exact match in
normal play, with blindness/darkness, and at `y = −64` confirming void darkness independence).
Kind: semantic. Confidence: high.

### CMFG-LAVA-002: Lava fog distances

- **Observer:** a player: how far the player sees in lava.
- **Inputs:** the camera entity; `r`.
- **Behavior:** in `f32`, check in this order:
  1. When the camera entity is in Spectator mode: `es = −8` and `ee = 8 · r` (half of the render
     distance `16 · r` in blocks).
  2. Else, when the camera entity is a living entity with the Fire Resistance effect: `es = 0` and
     `ee = 5`.
  3. Else: `es = 0.25` and `ee = 1`.
  4. `se = ee` and `ce = ee`.
- **Postconditions:**
  - Spectator mode takes priority over Fire Resistance.
  - The amplifier and the duration that remains of Fire Resistance do not change `es` or `ee`.
  - Without Spectator mode or Fire Resistance, objects at `1` block or farther are fully fogged.
  - With Fire Resistance, objects at `5` blocks or farther are fully fogged.

Provenance: `source_suggested_black_box_confirmed` for the visibility ordering (normal dense,
Fire Resistance brighter and farther, Spectator clear through lava) and exact end distances
(`d = 0.5` visible vs `d = 1` fully fogged without Fire Resistance; `d = 2` and `d = 4` visible vs
`d = 5` fully fogged with Fire Resistance); `source_suggested` for exact start distances (`0.25`,
`0`, `−8`) and Spectator `8 · r`. Kind: semantic. Confidence: high for mode ordering and end
distances, medium for start distances.

---

## 4. Powder snow fog

### CMFG-SNOW-001: Powder snow fog colour

- **Observer:** a player: the pale blue-grey colour of powder snow fog.
- **Inputs:** camera medium powder snow.
- **Behavior:**
  1. The base colour is the constant `#9fbbcc`: bytes `(159, 187, 204)`, which are `f32` values
     `(0.62352941, 0.73333333, 0.8)`.
  2. Void darkness (CFOG-COL-002) does not apply.
  3. The alpha of `C` is `1`.
- **Postconditions:**
  - Time of day, biome and weather do not change the powder snow fog colour.

Provenance: `source_suggested_black_box_confirmed` for exact colour `#9fbbcc` = `(159, 187, 204)`
in normal play, with Fire Resistance, with blindness/darkness, and in a non-flat world at `y = −63`
(`eye = −61.38`) on solid bedrock matching `y = 21` identically (void darkness does not apply).
Kind: semantic. Confidence: high.

### CMFG-SNOW-002: Powder snow fog distances

- **Observer:** a player: how far the player sees inside powder snow.
- **Inputs:** the camera entity; `r`.
- **Behavior:** in `f32`:
  1. When the camera entity is in Spectator mode: `es = −8` and `ee = 8 · r` (half of the render
     distance `16 · r` in blocks).
  2. Else: `es = 0` and `ee = 2`.
  3. `se = ee` and `ce = ee`.
- **Postconditions:**
  - Outside Spectator mode, objects at `2` blocks or farther are fully fogged.
  - Fire Resistance does not change powder snow fog.

Provenance: `source_suggested_black_box_confirmed` for dense fog in normal play, Fire Resistance
independence, clear view in Spectator mode, and exact end distance `ee = 2` (`d = 1` black wall
visible vs `d = 2` fully fogged to powder snow colour); `source_suggested` for exact start distance
`0` and Spectator `8 · r`. Kind: semantic. Confidence: high for mode ordering, Fire Resistance
independence and `ee = 2`, medium for start distances.

---

## 5. Constants

| Constant | Value | Unit | Rule |
|----------|-------|------|------|
| underwater vision timer max | 600 | ticks | CMFG-WATR-001 |
| underwater vision timer quick phase | 100 | ticks | CMFG-WATR-002 |
| underwater vision quick fraction | 0.6 | — | CMFG-WATR-002 |
| underwater vision rate, normal | +1 | per tick | CMFG-WATR-001 |
| underwater vision rate, Spectator | +10 | per tick | CMFG-WATR-001 |
| underwater vision decay rate | −10 | per tick | CMFG-WATR-001 |
| minimum water end-distance factor | 0.25 | — | CMFG-WATR-004 |
| default `visual/water_fog_color` | `#050533` | RGB | CMFG-WATR-003 |
| default `visual/water_fog_start_distance` | −8 | blocks | CMFG-WATR-004 |
| default `visual/water_fog_end_distance` | 96 | blocks | CMFG-WATR-004 |
| underwater sky occluder angles | 40, 20 | degrees | CMFG-WATR-004 |
| lava fog colour | `#991900` | RGB | CMFG-LAVA-001 |
| lava start and end, normal | 0.25, 1 | blocks | CMFG-LAVA-002 |
| lava start and end, Fire Resistance | 0, 5 | blocks | CMFG-LAVA-002 |
| lava start and end, Spectator | −8, `8 · r` | blocks | CMFG-LAVA-002 |
| powder snow fog colour | `#9fbbcc` | RGB | CMFG-SNOW-001 |
| powder snow start and end, normal | 0, 2 | blocks | CMFG-SNOW-002 |
| powder snow start and end, Spectator | −8, `8 · r` | blocks | CMFG-SNOW-002 |

---

## 6. Parity tests

Unless a test states otherwise, the camera entity is the local player in Survival mode, the
dimension is the overworld (`min_y = −64`, normal world with `o = 32`), `y = 80`, `r = 12`
(`rs = 172.8`, `re = 192`), and the biome uses the default water fog attributes (`#050533`,
`Ws = −8`, `We = 96`).

### CMFG-TEST-001: Default water fog adaptation curve

- **Inputs:** camera medium water, local player's eye in water, `tv` at the values in the table.
- **Postconditions:** `es = −8` and `se = ce = ee` for each row.

  | `tv` | `w` | `max(0.25, w)` | `ee` | `C` bytes | `v` at `ds = 0` |
  |------|-----|----------------|------|-----------|-----------------|
  | 0 | 0.000000 | 0.25 | 24.0 | (5, 5, 51) | 0.250000 |
  | 40 | 0.240000 | 0.25 | 24.0 | (10, 10, 100) | 0.250000 |
  | 50 | 0.300000 | 0.30 | 28.8 | (11, 11, 112) | 0.217391 |
  | 100 | 0.600000 | 0.60 | 57.6 | (17, 17, 173) | 0.121951 |
  | 350 | 0.800000 | 0.80 | 76.8 | (21, 21, 214) | 0.094340 |
  | 600 | 1.000000 | 1.00 | 96.0 | (25, 25, 255) | 0.076923 |

- At `tv = 0`, `ramp(8, −8, 24) = 0.5` and `ramp(16, −8, 24) = 0.75`.
- At `tv = 600`, `ramp(44, −8, 96) = 0.5`.

### CMFG-TEST-002: Swamp biome water fog

- **Inputs:** biome `minecraft:swamp` (`W0 = #232317`, `Ws = −8`, `We = 81.6`).
- **Postconditions:**
  - At `tv = 0`: `w = 0`, `ee = 20.4`, `C = (35, 35, 23)`.
  - At `tv = 100`: `w = 0.6`, `ee = 48.96`, `C = (167, 167, 110)`.
  - At `tv = 600`: `w = 1`, `ee = 81.6`, `C = (255, 255, 168)`.

### CMFG-TEST-003: Water fog with void darkness

- **Inputs:** default overworld water attributes, `tv` as listed.
- **Postconditions:**
  - At `y = −50`, `a = 0.5625` and `(1 − a)² = 0.19140625`.
    - At `tv = 0`: `C = (1, 1, 10)` (`(0.003753, 0.003753, 0.038281)`).
    - At `tv = 600`: the brightness scale cancels void darkness, so `C = (25, 25, 255)`.
  - At `y = −64`, `a = 1`, so `C = (0, 0, 0)` for both `tv = 0` and `tv = 600`.

### CMFG-TEST-004: Lava fog variants

- **Inputs:** camera medium lava, `r = 12`.
- **Postconditions:** `C = (153, 25, 0)` for all three cases, including at `y = −64`.
  - Survival, no Fire Resistance: `es = 0.25`, `ee = 1`, `se = ce = 1`. At `ds = 0.5`,
    `v = 0.333333`.
  - Survival, Fire Resistance: `es = 0`, `ee = 5`, `se = ce = 5`. At `ds = 2.5`, `v = 0.5`.
  - Spectator (with or without Fire Resistance): `es = −8`, `ee = 96`, `se = ce = 96`. At
    `ds = 44`, `v = 0.5`.

### CMFG-TEST-005: Powder snow fog variants

- **Inputs:** camera medium powder snow, `r = 12`.
- **Postconditions:** `C = (159, 187, 204)` for both cases, including at `y = −64`.
  - Survival (with or without Fire Resistance): `es = 0`, `ee = 2`, `se = ce = 2`. At `ds = 1`,
    `v = 0.5`.
  - Spectator: `es = −8`, `ee = 96`, `se = ce = 96`. At `ds = 44`, `v = 0.5`.

### CMFG-TEST-006: Priority and render-distance interaction

- **Inputs:** three separate cases.
- **Postconditions:**
  - Camera medium lava with blindness and darkness active: colour is `#991900`, and distances are
    those of CMFG-LAVA-002.
  - Camera position in a water cell at or above the surface height `H`, with a near-plane point in
    `minecraft:powder_snow`: medium is powder snow (CFOG-TYPE-001), colour is `#9fbbcc`, and
    distances are those of CMFG-SNOW-002.
  - Camera medium water, `tv = 600` (`ee = 96`), `r = 2` (`rs = 28`, `re = 32`): at offset
    `(32, 0, 0)`, `ve = 0.384615`, `vr = 1`, and `v = 1`.

---

## 7. Intentional deviations

### CMFG-DEV-001: Brightness scale guard uses the maximum channel

- **Rule:** CMFG-WATR-003, step 4.
- **Reference:** the client applies the brightness scale only when all three channels `r`, `g` and
  `b` are non-zero. If a data pack sets a colour with one zero channel (for example `#004488`),
  the client does not apply the brightness scale.
- **Reason:** the brightness scale divides by `max(r, g, b)`. Only `(0, 0, 0)` causes division by
  zero. A test of `max(r, g, b) > 0` avoids a sudden loss of underwater brightness for custom data
  packs.
- **Visible to the client:** no for all vanilla biomes and the default `#050533`, because each has
  three non-zero channels. Yes for a custom data pack with a zero channel in
  `visual/water_fog_color`.
- **Bug reference:** none.
- **Test:** a differential test with a custom zero-channel `visual/water_fog_color` compares
  against `max(r, g, b) > 0`, and does not expect the client to skip the brightness scale.

---

## 8. Unresolved

1. CMFG-WATR-001: this document does not state whether `tv` resets when the client changes worlds
   or dimensions, or when the player respawns.
2. CMFG-WATR-001: the exact eye-in-water fluid test belongs to a player fluid-state
   specification (`CFOG-TYPE-001` tests the camera position, not the player eye position).
3. CMFG-PRIO-001: the fog formulas of blindness, darkness and night vision belong to a future
   status-effect fog specification.
4. CMFG-PRIO-001: the world darkness factor of a boss bar belongs to a future boss-bar
   specification (`client-fog.md`, section 0.5).
