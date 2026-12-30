# Noise terrain: the carving range, the eroded badlands extension, the points of a spline and the climate parameters

Version: see `assets/minecraft/version.json`.

This document states the vertical range in which carvers mark blocks, and the extension of the
terrain column in the biome `minecraft:eroded_badlands`. It also states which points a spline of a
density function can have, and the value of a spline with one point. It states the forms of the
climate parameters of a biome source. It does not state the noise of
the terrain, the shape of a cave or a canyon, or the surface rules. The steps of world generation
are in `generation-stages.md`.

## 0. Conventions

### 0.1 Terms

- **Dimension range**: the lowest block y `Dmin` and the height `Dh` of the dimension type.
  `Dmax` is `Dmin + Dh − 1`.
- **Generator range**: the fields `min_y` and `height` of the noise settings of the generator. They
  are `Gmin` and `Gh`.
- **Noise range**: the integers from `max(Dmin, Gmin)` to `min(Dmax, Gmin + Gh − 1)`. The noise
  terrain has blocks in this range only.
- **Anchor range**: the lowest y `Amin` and the highest y `Amax` that a vertical anchor of a carver
  uses. `Amin` is `max(Dmin, Gmin)`. `Amax` is `Amin + min(Dh, Gh) − 1`.
- **Carving mask**: the set of blocks of one column of 16 × 16 blocks that the carvers of the
  neighbour columns marked as carved. The terrain turns a marked block into air or fluid, except a
  block with the block tag `minecraft:uncarvable`.
- **Noise column**: the blocks of one x and z of the terrain before the surface rules. Each block
  is air, solid or a fluid.
- **Top of a noise column**: the highest y of a block that is not air. It is the lowest y of the
  noise range minus 1 when the column has only air.
- **Spline**: the field `spline` of a density function of the type `minecraft:spline`, or the
  field `value` of a point. A spline is a number or an object with the fields `coordinate` and
  `points`. A spline object is a spline that is an object.
- **Point**: an element of the list `points` of a spline object. A point has the fields
  `location`, `value` and `derivative`. The field `value` is a spline.
- **Coordinate value**: the value of the density function `coordinate` of a spline object, at the
  position that the game evaluates. It is a 32-bit float.

### 0.2 Provenance and confidence

The labels of `registry.md`, section 0.3, apply. The kinds of rule are those of `README.md`,
section "Semantics, not accidents".

### 0.3 ID prefixes

| Prefix | Subject |
|--------|---------|
| `NTR-CAR` | the carving mask |
| `NTR-SRF` | the extension of the terrain column |
| `NTR-SPL` | the points of a spline |
| `NTR-CLI` | the climate parameters of a biome source |
| `NTR-DEV` | intentional deviations of this document |

---

## 1. Carvers

### NTR-CAR-001: The range of the carving mask

- **Observer:** a player and a data pack. A noise settings file that is not as high as the
  dimension changes which blocks the carvers remove.
- **Behavior:** the carving mask holds the blocks with y from `lo` to `hi`, with these values:
  - `lo` is `Amin + 1`.
  - `hi` is `min(Amax, Dmax) − p`.
  - `p` is 7. For a column that the game upgrades from a save of an older version, `p` is 0.
- A carver that marks the blocks of an ellipsoid with the centre y `cy` and the vertical radius `r`
  marks only blocks with y from `max(floor(cy − r), lo + 1)` to `min(floor(cy + r) + 1, hi)`.
  The skip test of the carver can leave out some of them.
- The rule has no other clamp. When `Gmin` is lower than `Dmin` and the highest y of the generator
  range is lower than `Dmax`, `Amax` is higher than the top of the noise range. Then `hi` is
  higher than that top, and the 7 protected blocks are above the terrain. The mask keeps this `hi`.
- When `hi` is less than `lo`, the mask holds no block and no carver marks a block.
- For a dimension whose range is the generator range, `lo` is `Dmin + 1` and `hi` is `Dmax − p`.
  This is the case of each dimension of the game.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. The rule for `hi < lo` is
`design`.

---

## 2. Extension of the terrain column

### NTR-SRF-001: Pillars in eroded badlands

- **Observer:** a player. Pillars of terracotta stand in the biome. A data pack with a noise range
  that is lower than the pillars gets columns of full height.
- **Inputs:** a noise column, with the block coordinates `x` and `z`, the noise range, and the
  three noises `minecraft:badlands_surface`, `minecraft:badlands_pillar` and
  `minecraft:badlands_pillar_roof`. Each noise returns a 32-bit float.
- **Behavior:** the extension applies when the biome at `(x, top + 1, z)` is
  `minecraft:eroded_badlands`. `top` is the top of the noise column. The extension runs after the
  noise terrain of the column, and before the surface rules. It changes the noise column in these
  steps:
  1. Let `a` be the absolute value of `badlands_surface(x, 0, z)` × 8.25, in double precision.
     Let `b` be `badlands_pillar(0.2·x, 0, 0.2·z)` × 15.0, in 32-bit float precision, and then
     widened to double. Let `depth` be the smaller of `a` and `b`.
  2. When `depth` is 0 or less, stop.
  3. Let `roofValue` be the absolute value of `badlands_pillar_roof(0.75·x, 0, 0.75·z)` × 1.5, in
     double precision.
  4. Let `pillarTop` be `64.0 + min(depth × depth × 2.5, ceil(roofValue × 50.0) + 24.0)`.
  5. Let `start` be the smaller of `floor(pillarTop)` and the highest y of the noise range.
  6. When `top + 1` is greater than `start`, stop.
  7. Look at the blocks from `start` down to the lowest y of the noise range. Stop at the first
     solid block. When a block before it is water, stop the whole extension.
  8. Else mark as solid each block from `start` down, until the first block that is not air.
     Stop also at the lowest y of the noise range.
- A block of another fluid, for example lava, does not stop step 7, and it stops step 8.
- A noise range that ends below `floor(pillarTop)` gets a column that stops at its highest y.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium.

---

## 3. Splines of the density functions

### NTR-SPL-001: The number of points

- **Observer:** a data pack. A spline that the game refuses stops the load of the data pack.
- **Behavior:**
  1. A spline object with an empty list `points` fails to decode. The load fails (REG-ENTRY-003,
     REG-ERR-001).
  2. A spline object with one point decodes.
- The rule applies to each spline object, also to a spline object in the field `value` of a point.

Provenance: `source_suggested_black_box_confirmed` by NTR-E1 and NTR-E2. Kind: semantic.
Confidence: high.

### NTR-SPL-002: The order of the locations

- **Observer:** a data pack. The order of the points changes the terrain, or the load of the data
  pack.
- **Behavior:** a spline object decodes only when the `location` of each point is more than the
  `location` of the point before it in the list. These spline objects fail to decode, and the load
  fails (REG-ENTRY-003, REG-ERR-001):
  - a spline object with two points that have the same `location`;
  - a spline object with a point whose `location` is less than the `location` of the point before
    it.
- The rule applies to each spline object, also to a spline object in the field `value` of a point.

Provenance: `design`. Kind: deviation (NTR-DEV-001). Confidence: high.

### NTR-SPL-003: The value of a spline with one point

- **Observer:** a player and a data pack. The terrain of a noise generator follows the value of
  its density functions.
- **Inputs:** a spline object with one point, with the `location` `L`, the `derivative` `D`, and
  the value `V` of its spline `value` at the same position. The coordinate value `x`.
- **Behavior:**
  1. When `x` is a NaN, the result is a NaN.
  2. When `D` is 0, the result is `V`.
  3. Else the result is `V + D × (x − L)`. Each operation is in 32-bit float precision, in this
     order: the difference, the product, the sum.
- The rule applies when `x` is less than `L`, and when `x` is more than `L`.

Provenance: `source_suggested_black_box_confirmed` by NTR-E1. Kind: semantic. Confidence: high.

### NTR-SPL-004: The fields of a spline object and of a point

- **Observer:** a data pack. A spline that the game refuses stops the load of the data pack.
- **Behavior:**
  1. The fields `coordinate` and `points` of a spline object are required. The fields `location`,
     `value` and `derivative` of a point are required. A spline object or a point without one of
     them fails to decode, and the load fails (REG-ENTRY-003, REG-ERR-001).
  2. The decode ignores each other field of a spline object and of a point (REG-ENTRY-003).
- The rule applies to each spline object, also to a spline object in the field `value` of a point.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium.

## 4. Climate parameters of a multi-noise biome source

### NTR-CLI-001: The forms of a climate parameter

- **Observer:** a data pack and a saved world. A value that the game refuses stops the load.
- **Inputs:** the object `parameters` of an element of the list `biomes` of a biome source of the
  type `minecraft:multi_noise`. The source is JSON of a data pack or NBT of a saved world.
- **Behavior:**
  1. The fields `temperature`, `humidity`, `continentalness`, `erosion`, `depth`, `weirdness` and
     `offset` are required. The decode ignores each other field (REG-ENTRY-003).
  2. Each field other than `offset` is a range. It has one of three forms, in this order:
     - a number `v`: the range from `v` to `v`;
     - a list of exactly 2 numbers `[min, max]`;
     - an object with the required numbers `min` and `max`.
  3. Each number of a range is a 32-bit float from −2 to 2. `min` must not be more than `max`.
  4. `offset` is a number from 0 to 1. It has no other form.
  5. Another value fails to decode, and the load fails (REG-ERR-001).
- **Examples:**

| Value of `temperature` | Result |
|------------------------|--------|
| `0.5` | the range from 0.5 to 0.5 |
| `[-1, 0.5]` | the range from −1 to 0.5 |
| `{"min": -1.0, "max": 0.5}` | the range from −1 to 0.5 |
| `[0.5, -1]` | the load fails |
| `[0.5]`, `[0, 0.5, 1]` | the load fails |
| `2.5` | the load fails |

Provenance: `source_suggested`. Kind: semantic. Confidence: high. Experiment: NTR-E3.

---

## Experiments

Each experiment runs the server jar that `tools/vanilla-server/run.sh fetch` gets, with a new
world, the seed `42` and no player. The property `pause-when-empty-seconds` is 0. The script
`tools/vanilla-server/experiments/spline-points/make_pack.py` writes the data packs
`spline-points` and `spline-empty`. Run it as
`python3 -I tools/vanilla-server/experiments/spline-points/make_pack.py <root> <folder>`.

The pack `spline-points` adds the density functions `t:unordered`, `t:equal` and `t:single`. Each
one is a `minecraft:spline` whose coordinate value is the block y. The pack also adds one dimension
for each density function, with the same name. The dimension has a noise generator, the biome
`minecraft:the_void`, stone where the final density is more than 0, and air in all other places.
The final density is the density function of the same name.

| Spline | Points as (`location`, `value`, `derivative`) |
|--------|-----------------------------------------------|
| `t:unordered` | (−64, 1, 0), (100, −1, 0), (0, 1, 0), (320, −1, 0) |
| `t:equal` | (−64, 1, 0), (50, 1, 0), (50, −1, 0), (320, −1, 0) |
| `t:single` | (64, 10, −0.5) |

The pack `spline-empty` adds the density function `t:empty`, a `minecraft:spline` with an empty
list `points`.

| Experiment | Rules | Steps | Result |
|------------|-------|-------|--------|
| NTR-E1 | NTR-SPL-001, NTR-SPL-003 | Put the pack `spline-points` in the folder `datapacks` of the world. Start the server. Send the lines of `tools/vanilla-server/experiments/spline-points/queries.commands` to the console. Wait 10 seconds after the lines with `forceload`. | The server starts with the three dimensions. At `x = 1000`, `z = 1000`, `t:single` has stone at y 0 and 80, and air at y 90 and 300. NTR-DEV-001 states the results of the two other dimensions. |
| NTR-E2 | NTR-SPL-001 | Put the packs `spline-points` and `spline-empty` in the folder `datapacks` of a new world. Start the server. | The server does not start. The log names the entry `t:empty` of the registry `minecraft:worldgen/density_function`, and no other entry. |
| NTR-E3 | NTR-CLI-001 | Make a data pack with one dimension that has a `minecraft:multi_noise` biome source with one biome. Give `temperature` each value of the table of NTR-CLI-001 in turn. Start the server each time. | No run yet. NTR-CLI-001 states the expected result. |

---

## Unresolved

None.

## Intentional deviations

### NTR-DEV-001: Locations that are not in ascending order

- **Rule:** NTR-SPL-002.
- **Reference:** the game accepts a spline object with equal locations or with locations in a
  different order. When the coordinate value `x` is not a NaN, the game selects the points in this
  way:
  1. When `x` is at or below the `location` of the first point of the list, the result comes from
     the first point, as in NTR-SPL-003.
  2. Else, when `x` is at or above the `location` of the last point of the list, the result comes
     from the last point, as in NTR-SPL-003.
  3. Else, the game takes the first two adjacent points of the list whose locations `a` and `b`
     agree with `a ≤ x < b`. It interpolates between these two points. Such a pair always
     exists, and `b − a` is more than 0.

  At a `location` that two adjacent points share, the result jumps. NTR-E1 shows the two
  effects at `x = 1000`, `z = 1000`:
  - The spline `t:unordered` gives stone at y 10 and 120, and air at y 30 and 200. At y 120,
    step 3 takes the third and the fourth point, with the locations 0 and 320. With the points
    in ascending order, the value at y 120 is less than 0.
  - The spline `t:equal` gives stone at y 40 and 49, and air at y 50 and 60.
- **Reason:** a spline is a function over points in ascending order, and the splines of the
  vanilla data pack obey this order. With other points, the result depends on the order of the
  list, and the terrain can jump.
- **Visible to the client:** no. A data pack with such a spline loads in the game. By NTR-SPL-002,
  the load of that data pack fails.
- **Bug reference:** `none`.
- **Test:** a differential test does not use a spline object with equal or descending locations.
