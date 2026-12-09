# Noise terrain: the carving range and the eroded badlands extension

Version: see `assets/minecraft/version.json`.

This document states the vertical range in which carvers mark blocks, and the extension of the
terrain column in the biome `minecraft:eroded_badlands`. It does not state the noise of the
terrain, the shape of a cave or a canyon, or the surface rules. The steps of world generation are
in `generation-stages.md`.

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

### 0.2 Provenance and confidence

The labels of `registry.md`, section 0.3, apply. The kinds of rule are those of `README.md`,
section "Semantics, not accidents".

### 0.3 ID prefixes

| Prefix | Subject |
|--------|---------|
| `NTR-CAR` | the carving mask |
| `NTR-SRF` | the extension of the terrain column |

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
     widened to double. Let `buffer` be the smaller of `a` and `b`.
  2. When `buffer` is 0 or less, stop.
  3. Let `floorValue` be the absolute value of `badlands_pillar_roof(0.75·x, 0, 0.75·z)` × 1.5, in
     double precision.
  4. Let `extensionTop` be `64.0 + min(buffer × buffer × 2.5, ceil(floorValue × 50.0) + 24.0)`.
  5. Let `start` be the smaller of `floor(extensionTop)` and the highest y of the noise range.
  6. When `top + 1` is greater than `start`, stop.
  7. Look at the blocks from `start` down to the lowest y of the noise range. Stop at the first
     solid block. When a block before it is water, stop the whole extension.
  8. Else mark as solid each block from `start` down, until the first block that is not air.
     Stop also at the lowest y of the noise range.
- A block of another fluid, for example lava, does not stop step 7, and it stops step 8.
- A noise range that ends below `floor(extensionTop)` gets a column that stops at its highest y.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium.

---

## Unresolved

- The anchor range is `Amin` to `Amax`, and `Amax` uses the smaller of the two heights. When
  `Gmin` is lower than `Dmin` and the highest y of the generator range is lower than `Dmax`, `Amax`
  is higher than the top of the noise range. Then `hi` of NTR-CAR-001 can be higher than that top,
  and the 7 protected blocks are above the terrain. The owner decides whether mcrs keeps this
  result or uses the top of the noise range.
