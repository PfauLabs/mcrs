# Biome tint: behavioural specification

Version: see `assets/minecraft/version.json`.

This document states the tint colour that the client gives to a block or a fluid of a section. It
states which blocks have a tint, which biomes give the colour, and how the client blends the colours
of a square of columns. It also states when the client computes the colours again.

## 0. Conventions

### 0.1 Terms

- **Column**: the blocks with one block coordinate `x` and one block coordinate `z`.
- **Chunk**, **section** and **stored biome**: as `section-biomes.md`, section 0.1, defines them.
- **Held chunk**: a chunk that the client received and did not remove.
- **Tint index**: the field `tintindex` of a face of a block model (`block-face-bake.md`,
  BFB-IN-002).
- **Tint colour**: the colour that multiplies the texel of a face (`block-smooth-light.md`,
  BSL-OUT-004).
- **Biome layer**: one of the four colours that a biome gives: grass, foliage, dry foliage and
  water.
- **Biome colour**: the colour that one biome gives for one biome layer at one column
  (TINT-COL-001).
- **Tint position**: the block position that gives the blend square of a face (TINT-POS-001).
- **Radius** (`r`): the value of the option of TINT-BLD-002.
- **Blend square**: the columns that one tint colour reads (TINT-BLD-001).
- **Blended colour**: the result of TINT-BLD-001.
- **Swamp noise**: the function of TINT-COL-003.
- `floor(v)`: the largest integer that is not larger than `v`.
- `f32` is a 32-bit IEEE 754 value. `f64` is a 64-bit IEEE 754 value.

A colour is written `RRGGBB` in hexadecimal digits. Each channel is an integer from 0 to 255.
**White** is `FFFFFF`.

### 0.2 Provenance, confidence and observer

The labels of `registry.md`, section 0.3, apply. The kinds of rule are those of `README.md`,
section "Semantics, not accidents". The observer of each rule is a player who looks at the image,
or a screenshot of the image.

`source_suggested_black_box_confirmed` marks a rule that comes from the reference and agrees with an
artefact of section 0.5. Section 8 states the experiments that made the artefacts.

### 0.3 ID prefixes

| Prefix | Subject |
|--------|---------|
| `TINT-BLK` | the blocks that have a tint, and the colours that no biome gives |
| `TINT-POS` | the tint position |
| `TINT-BLD` | the blend |
| `TINT-COL` | the colour of one biome at one column |
| `TINT-WAT` | the tint of water |
| `TINT-CHG` | the events that change a colour |
| `TINT-TEST` | the worked examples |
| `TINT-EXP` | the experiments |
| `TINT-DEV` | the intentional deviations |

### 0.4 Scope

In scope: the tint colour of the blocks and the fluids that the client draws as part of a section.

Out of scope, one line for each:

- The stored biomes and the packets that carry them (`section-biomes.md`).
- The product of the texel, the tint colour, the shade and the light (`block-smooth-light.md`,
  BSL-OUT-004, and `block-face-bake.md`, BFB-OUT-003).
- The images of the colormaps (`resource-pack-layers.md`, RPL-TEX-009).
- The shape and the textures of a fluid, and the neighbours that select an overlay texture.
- The tint of an item, of a particle and of a block that moves.

### 0.5 Artefacts cited

The game made these files in the experiments of section 8. A rule cites them by file name:

| File | Content |
|------|---------|
| `crates/render/model/mcrs_minecraft_block_model/tests/fixtures/vanilla/biome_tint.json` | the colours that the client computes without a world: blocks, biomes, swamp noise and blends |
| `docs/spec/fixtures/biome-tint/biome_border.tints.json` | the faces of blocks and water across the border of TINT-TEST-001, the change of a block, and the image over the view |
| `docs/spec/fixtures/biome-tint/biome_heights.tints.json` | the faces of plants, leaves and water across a border between two heights |
| `docs/spec/fixtures/biome-tint/biome_swamp.tints.json` | the faces of grass and water across the border of TINT-TEST-004 |
| `docs/spec/fixtures/biome-tint/biome_changes.tints.json` | the faces of a row of grass after each event of TINT-CHG-001 |
| `docs/spec/fixtures/biome-tint/biome_presets.tints.json` | the radius of each graphics preset |

`tools/vanilla-oracle/README.md` states the keys of these files.

These paths are paths in the pinned client jar:

- `data/minecraft/worldgen/biome/*.json`: the fields `temperature`, `downfall` and `effects`;
- `assets/minecraft/models/block/*.json` and `assets/minecraft/blockstates/*.json`: the tint
  indices;
- `assets/minecraft/textures/colormap/*.png`: the colormaps;
- `assets/minecraft/lang/en_us.json`: the texts of the option.

---

## 1. Blocks

### TINT-BLK-001: Blocks with a tint

- **Inputs:** the block and the tint index of a face.
- **Behavior:** the client takes the tint colour from this table.

| Blocks | Tint index | Tint colour |
|--------|------------|-------------|
| `grass_block`, `short_grass`, `fern`, `potted_fern`, `bush`, `sugar_cane`, `tall_grass`, `large_fern` | 0 | blended colour, grass |
| `pink_petals`, `wildflowers` | 0 | white |
| `pink_petals`, `wildflowers` | 1 | blended colour, grass |
| `oak_leaves`, `jungle_leaves`, `acacia_leaves`, `dark_oak_leaves`, `mangrove_leaves`, `vine` | 0 | blended colour, foliage |
| `leaf_litter` | 0 | blended colour, dry foliage |
| `water_cauldron` | 0 | blended colour, water |
| `spruce_leaves` | 0 | `619961` |
| `birch_leaves` | 0 | `80A755` |
| `lily_pad` | 0 | `208030` |
| `attached_melon_stem`, `attached_pumpkin_stem` | 0 | `E0C71C` |
| `melon_stem`, `pumpkin_stem` | 0 | TINT-BLK-002 |
| `redstone_wire` | 0 | TINT-BLK-002 |

- **No tint:** the tint colour is white in each of these cases:
  - the face has no tint index;
  - the table does not list the block;
  - the table lists the block, but not the tint index.
- **Edge cases:** the models of `cherry_leaves`, `pale_oak_leaves`, `bamboo`, `bamboo_sapling`,
  `lava_cauldron`, `powder_snow_cauldron` and `stonecutter` have faces with the tint index 0. The
  table does not list these blocks, so their tint colour is white.
- **Fluids:** TINT-WAT-001 states the tint of water. Lava has the tint colour white.

Provenance: `source_suggested_black_box_confirmed`. Artefacts: `biome_tint.json`,
`biome_border.tints.json`. Kind: semantic. Confidence: high.

### TINT-BLK-002: Colours from a block state

- **Inputs:** the property `age` of a stem, from 0 to 7, or the property `power` of redstone wire,
  from 0 to 15.
- **Stem:** the red, green and blue channels are `32 · age`, `255 − 8 · age` and `4 · age`.
- **Redstone wire:** let `p = power / 15` in `f32`. The channels are `floor(255 · c)`, with these
  values of `c` in `f32`:
  - red: `0.6 · p + 0.4` when `power` is more than 0, and `0.3` when `power` is 0;
  - green: `0.7 · p² − 0.5`, limited to the range from 0 to 1;
  - blue: `0.6 · p² − 0.7`, limited to the range from 0 to 1.
- **Results:**

| Input | Colours, from the lowest value of the property to the highest value |
|-------|------------------------------------------------------------|
| `age` | `00FF00`, `20F704`, `40EF08`, `60E70C`, `80DF10`, `A0D714`, `C0CF18`, `E0C71C` |
| `power` | `4C0000`, `700000`, `7A0000`, `840000`, `8E0000`, `990000`, `A30000`, `AD0000`, `B70000`, `C10000`, `CC0000`, `D60000`, `E00000`, `EA0600`, `F41B00`, `FF3200` |

- **Postconditions:** no biome and no neighbour block changes these colours.

Provenance: `source_suggested_black_box_confirmed`. Artefact: `biome_tint.json`. Kind: semantic.
Confidence: high.

---

## 2. Tint position

### TINT-POS-001: Tint position of a block

- **Inputs:** a block with a blended colour (TINT-BLK-001) at the block position `(x, y, z)`.
- **Behavior:**
  1. The tint position is `(x, y, z)`.
  2. For the upper half of `tall_grass` and of `large_fern`, the tint position is `(x, y − 1, z)`.
     The upper half is the block with the property `half` equal to `upper`.
- **Postconditions:**
  - Each face and each vertex of the block that has the same biome layer has the same tint colour.
    The client does not interpolate a tint colour across a block.
  - The two halves of one plant have the same tint colour.
  - Each block of a tall `sugar_cane` has its own tint position.
- **Edge cases:** step 2 does not read the block at `y − 1`.

Provenance: `source_suggested_black_box_confirmed`. Artefacts: `biome_tint.json`,
`biome_border.tints.json`, `biome_heights.tints.json`. Kind: semantic. Confidence: high.

---

## 3. Blend

### TINT-BLD-001: Blended colour

- **Inputs:** a tint position `(x, y, z)`, a biome layer, and the radius `r`.
- **Blend square:** the `N = (2 · r + 1)²` columns `(x + dx, z + dz)`. `dx` and `dz` are the
  integers from `−r` to `r`.
- **Behavior:**
  1. For each column `(cx, cz)` of the blend square, the client takes the biome at `(cx, y, cz)`
     (TINT-BLD-003).
  2. For that biome, the client takes the biome colour at the column `(cx, cz)` (TINT-COL-001). It
     must not use the column of the tint position.
  3. For each of the three channels, the client adds the `N` values as integers.
  4. The channel of the blended colour is `floor(sum / N)`.
- **Height:** each sample has the `y` of the tint position. The client does not blend along `y`.
- **Weight:** each column has the same weight.
- **Radius 0:** the blend square has one column. The blended colour is the biome colour of the
  biome at the tint position.
- **Postconditions:**
  - When each column gives the same biome colour, the blended colour is that colour.
  - The mean is on the channel bytes. The client does not convert them to linear light.
  - The blend square can cross the edge of a section or of a chunk. The edge has no effect.

Provenance: `source_suggested_black_box_confirmed`. Artefacts: `biome_tint.json`,
`biome_border.tints.json`, `biome_swamp.tints.json`. Kind: semantic. Confidence: high.

### TINT-BLD-002: Radius

- **Inputs:** the video option `options.biomeBlendRadius`, "Biome Blend".
- **Behavior:** the radius is an integer from 0 to 7. The default is 2. The step is 1.
- **Text:** the value text of the option is the translation `options.biomeBlendRadius.<n>`, with
  `n = 2 · r + 1`. An example is `5x5 (Normal)` for the radius 2.
- **Store:** the key in the vanilla options file is `biomeBlendRadius`. The value is the integer.
- **Presets:** the graphics presets set the radius. Fast sets 1, Fancy sets 2 and Fabulous sets 2.
- **Layers:** the same radius applies to the four biome layers.

Provenance: `source_suggested_black_box_confirmed`; `black_box_confirmed` for the texts. Artefacts:
`biome_tint.json`, `biome_border.tints.json`, `biome_presets.tints.json`. Kind: semantic.
Confidence: high.

### TINT-BLD-003: Biome of a sample

- **Inputs:** a sample position `(cx, y, cz)`.
- **Behavior:**
  1. In a held chunk, the biome is the stored biome at `(cx, y', cz)`. `y'` is `y`, limited to the
     range from the lowest block to the highest block of the dimension.
  2. When the client does not hold the chunk of the column, the biome is `minecraft:plains`. The
     column still counts in `N`.
- **Above and below the world:** a sample above the world reads the highest block of its column. A
  sample below the world reads the lowest block. Such a sample occurs for the upper half of a plant
  at the lowest block of the world (TINT-POS-001).
- **First image of a section:** the client draws a section for the first time only when it holds
  the eight chunks around its chunk. The radius is at most 7, so the first colours of a section
  never use step 2.
- **Postconditions:** a section without blocks still has stored biomes. A sample in it reads them.

Provenance: `source_suggested_black_box_confirmed`. Artefacts: `biome_tint.json`,
`biome_changes.tints.json`. Kind: semantic. Confidence: high.

---

## 4. Colour of a biome

### TINT-COL-001: Biome colour

- **Inputs:** a biome, a biome layer and a column `(cx, cz)`.
- **Behavior:** the client takes the first source of the row that the biome has.

| Biome layer | First source | Second source |
|-------------|--------------|---------------|
| grass | `effects.grass_color`, then TINT-COL-002 | the colormap `grass.png`, then TINT-COL-002 |
| foliage | `effects.foliage_color` | the colormap `foliage.png` |
| dry foliage | `effects.dry_foliage_color` | the colormap `dry_foliage.png` |
| water | `effects.water_color` | none, because the field is required |

- **Colormap:** the client reads the colormap with RPL-TEX-009 of `resource-pack-layers.md`. That
  rule also states the default colour of a colormap that has no pixel for the sample.
- **Colormap inputs:** `t` is the field `temperature` of the biome, and `d` is the field `downfall`.
  The two fields are `f32` values. The client limits each value to the range from 0 to 1 and
  converts it to `f64`. The sample then uses `f64`.
- **Postconditions:**
  - Only the grass of a biome with the modifier `swamp` depends on the column. Each other biome
    colour is the same at each column.
  - The height, the position and the field `temperature_modifier` do not change `t`.
- **Edge cases:** the conversion from `f32` can change the pixel. For `birch_forest`, `t` and `d`
  are the `f32` value nearest to `0.6`. The pixel is column 101 of row 163, and the grass is
  `88BB66`. With the `f64` value nearest to `0.6`, the pixel would be column 102, `88BB67`.
- **Results:** the vanilla data pack and the vanilla colormaps give these colours.

| Biome | Pixel (column, row) | Grass | Foliage | Dry foliage | Water |
|-------|---------------------|-------|---------|-------------|-------|
| `plains` | 50, 173 | `91BD59` | `77AB2F` | `A37546` | `3F76E4` |
| `desert` | 0, 255 | `BFB755` | `AEA42A` | `A38046` | `3F76E4` |
| `taiga` | 191, 203 | `86B783` | `68A464` | `9A764F` | `3F76E4` |
| `frozen_peaks` | 255, 255 | `80B497` | `60A17B` | `8F7A5A` | `3F76E4` |
| `cherry_grove` | 127, 152 | `B6DB61` | `B6DB61` | `A17148` | `5DB7EF` |
| `dark_forest` | 76, 112 | `507A32` | `59AE30` | `7B5334` | `3F76E4` |
| `swamp` | 50, 71 | TINT-COL-002 | `6A7039` | `7B5334` | `617B64` |

Provenance: `source_suggested_black_box_confirmed`; `black_box_confirmed` for the fields and the
pixels. Artefact: `biome_tint.json`. Kind: semantic. Confidence: high.

### TINT-COL-002: Grass modifiers

- **Inputs:** the grass colour `g` of TINT-COL-001 before the modifier, the field
  `effects.grass_color_modifier` of the biome, and the column `(cx, cz)`.
- **Behavior:** the modifier gives the grass colour.

| Modifier | Grass colour |
|----------|--------------|
| `none`, or no field | `g` |
| `dark_forest` | for the channels `R`, `G` and `B` of `g`: `floor(R / 2) + 20`, `floor(G / 2) + 26` and `floor(B / 2) + 5` |
| `swamp` | `4C763C` when the swamp noise at `(cx, cz)` is less than `−0.1`, else `6A7039` |

- **Postconditions:**
  - The modifier `dark_forest` also applies to a grass colour from `effects.grass_color`.
  - The modifier `swamp` does not use `g`. Neither `effects.grass_color` nor the colormap has an
    effect.
  - A modifier changes only the grass. The foliage, the dry foliage and the water of the biome stay.
- **Example:** the colormap gives `79C05A` for `dark_forest`. The channels are 121, 192 and 90. The
  grass colour is `507A32`, with the channels 80, 122 and 50.

Provenance: `source_suggested_black_box_confirmed`; `black_box_confirmed` for the modifier of each
biome. Artefact: `biome_tint.json`. Kind: semantic. Confidence: high.

### TINT-COL-003: Swamp noise

- **Inputs:** the integer block coordinates `(cx, cz)` of a column.
- **Behavior:** the swamp noise is a two-dimensional simplex noise at the point
  `(u, v) = (0.0225 · cx, 0.0225 · cz)` in `f64`. It does not depend on the world seed, on the
  dimension or on `y`.
- **Permutation table:** the generator is that of `block-model-resolution.md`, BMR-PICK-003, with
  the seed 2345.
  1. Call `next` six times and drop the results.
  2. Set `P[i] = i` for `i` from 0 to 255.
  3. For `i` from 0 to 255 in this order, exchange `P[i]` and `P[i + next_int(256 − i)]`.
- **Noise value:** let `F = (√3 − 1) / 2`, `G = (3 − √3) / 6`, and `H(a) = P[a mod 256]`.
  1. `i = floor(u + (u + v) · F)` and `j = floor(v + (u + v) · F)`.
  2. `x0 = u − i + (i + j) · G` and `y0 = v − j + (i + j) · G`.
  3. `(i1, j1)` is `(1, 0)` when `x0 > y0`, else `(0, 1)`.
  4. The three corners are:

| Corner | Offset | Gradient index |
|--------|--------|----------------|
| first | `(x0, y0)` | `H(i + H(j)) mod 12` |
| second | `(x0 − i1 + G, y0 − j1 + G)` | `H(i + i1 + H(j + j1)) mod 12` |
| third | `(x0 − 1 + 2 · G, y0 − 1 + 2 · G)` | `H(i + 1 + H(j + 1)) mod 12` |

  5. For a corner with the offset `(a, b)`, let `s = 0.5 − a² − b²`. The corner gives 0 when `s` is
     less than 0. Else it gives `s⁴ · (gx · a + gy · b)`.
  6. The noise value is 70 multiplied by the sum of the three corners, rounded to `f32`.
- **Gradients:** `(gx, gy)` for the indices from 0 to 11 are `(1, 1)`, `(−1, 1)`, `(1, −1)`,
  `(−1, −1)`, `(1, 0)`, `(−1, 0)`, `(1, 0)`, `(−1, 0)`, `(0, 1)`, `(0, −1)`, `(0, 1)` and
  `(0, −1)`.
- **Tolerance:** a parity test compares the noise with a tolerance of `1e-6`. It compares the
  colour of a column exactly when the noise is not within `1e-6` of `−0.1`.
- **Results:**

| `(cx, cz)` | Swamp noise | Grass of `swamp` |
|------------|-------------|------------------|
| `(0, 0)` | `0.0` | `6A7039` |
| `(16, 0)` | `0.302878` | `6A7039` |
| `(0, 16)` | `−0.166330` | `4C763C` |
| `(−1, −1)` | `−0.097643` | `6A7039` |
| `(100, −200)` | `0.322750` | `6A7039` |
| `(−1000, 1000)` | `0.249472` | `6A7039` |

Provenance: `source_suggested_black_box_confirmed`. Artefact: `biome_tint.json`. Kind: semantic.
Confidence: high.

---

## 5. Water

### TINT-WAT-001: Tint of a water cell

- **Inputs:** a block position with water. The water can be a source, flowing water, a bubble column
  or the water of a block that also holds water.
- **Behavior:** the tint position is the block position of the water. The tint colour is the blended
  colour for the biome layer water.
- **Faces:** each face of the water cell has this one colour: the top face, the bottom face, the
  four side faces, and the back side of a face. A side face does not read the biome of the
  neighbour cell. A slope of the top face does not change the tint position.
- **Postconditions:**
  - Two water cells of one column at different heights can have different colours.
  - The tint colour has no alpha. The transparency of water comes only from its textures.

Provenance: `source_suggested_black_box_confirmed`. Artefacts: `biome_border.tints.json`,
`biome_heights.tints.json`. Kind: semantic. Confidence: high.

### TINT-WAT-002: Overlays of water

- **Inputs:**
  - a side face of water that has the texture `minecraft:block/water_overlay`, for example against
    glass;
  - the image `textures/misc/underwater.png` over the view of a camera in water.
- **Behavior:**
  1. A side face with the overlay texture has the tint colour of TINT-WAT-001. The tint position is
     the water cell, not the cell of the glass.
  2. The image over the view has no biome tint. The biome of the camera does not change its colour.
     The three channels of its colour are equal.

Provenance: `source_suggested_black_box_confirmed`. Artefact: `biome_border.tints.json`. Kind:
semantic. Confidence: high.

---

## 6. Changes

### TINT-CHG-001: Events that change a tint colour

- **Behavior:** after one of these events, the client must show the tint colours of the new state.

| Event | Blocks and fluids that can change |
|-------|-----------------------------------|
| the client receives a chunk, also a chunk that it already holds | the chunk and its eight neighbours |
| the packet `chunks_biomes` changes the stored biomes of a held chunk | the chunk and its eight neighbours |
| the player changes the radius | each block and fluid |
| a reload of the resource packs ends | each block and fluid, because a colormap or a model can change |
| the player uses the chord F3 + A | each block and fluid (`client-debug-keys.md`, CDBG-CHD-001) |

- **Packet for a chunk that is not held:** the client must not use the biomes that the packet
  `chunks_biomes` has for such a chunk. The columns of the chunk follow TINT-BLD-003. The packet can
  cause a new computation of the colours of the neighbour chunks.
- **Reach:** the change of the biome of one block changes no colour at more than 7 columns along `x`
  or `z`. It changes no colour at another height, except the upper half of a plant one block above
  it. At the lowest block of the world, TINT-BLD-003 also applies.
- **Removed chunk:** the removal of a chunk changes no colour that the client shows. When the client
  computes a colour again after the removal, a column of the removed chunk can give its last held
  biome or `minecraft:plains`. The selection is unspecified.
- **Time:** the client can show the change in different sections at different frames. A parity test
  must not compare the frames before the last section has the new colours.

Provenance: `source_suggested_black_box_confirmed`. Artefacts: `biome_changes.tints.json`,
`biome_border.tints.json`. Kind: semantic; unspecified for the time and for the colours after a
removal. Confidence: high.

### TINT-CHG-002: Change of a block

- **Behavior:** the change of a block state changes no tint colour of another block or fluid. The
  tint colour of a block depends only on:
  - its own block state;
  - its block position;
  - the stored biomes;
  - the radius;
  - the resource packs.
- **Postconditions:** a player who puts a block next to grass sees no change of tint colour in the
  grass. The shade and the light of the grass can change.

Provenance: `source_suggested_black_box_confirmed`. Artefact: `biome_border.tints.json`. Kind:
semantic. Confidence: high.

---

## 7. Worked examples

The examples use the biomes of the vanilla data pack and the vanilla colormaps. Each chunk is held
unless the example states otherwise. A test compares each colour exactly.

### TINT-TEST-001: Vertical border at the radius 2

- **Setup:** the biome is `plains` for `x < 0` and `cherry_grove` for `x ≥ 0`, at each `y` and `z`.
  The radius is 2.
- **Result:** the number of `plains` columns is 25, 20, 15, 10, 5 and 0 for `x` from −3 to 2.

| `x` | Grass | Foliage | Dry foliage | Water |
|-----|-------|---------|-------------|-------|
| −3 | `91BD59` | `77AB2F` | `A37546` | `3F76E4` |
| −2 | `98C35A` | `83B439` | `A27446` | `4583E6` |
| −1 | `9FC95C` | `90BE43` | `A27346` | `4B90E8` |
| 0 | `A7CF5D` | `9CC74D` | `A17247` | `519DEA` |
| 1 | `AED55F` | `A9D157` | `A17147` | `57AAEC` |
| 2 | `B6DB61` | `B6DB61` | `A17148` | `5DB7EF` |

- **Calculation:** at `x` = −1, the red channel of the grass is
  `floor((15 · 145 + 10 · 182) / 25) = floor(159.8) = 159`, which is `9F`.

### TINT-TEST-002: The same border at the radius 0 and the radius 7

- **Setup:** the biomes of TINT-TEST-001.
- **Result:** the radius 0 gives a hard border. The radius 7 blends 15 columns along `x`.

| `x` | Grass, radius 0 | Water, radius 0 | Grass, radius 7 | Water, radius 7 |
|-----|-----------------|-----------------|-----------------|-----------------|
| −2 | `91BD59` | `3F76E4` | `9FC95C` | `4B90E8` |
| −1 | `91BD59` | `3F76E4` | `A2CB5C` | `4D94E9` |
| 0 | `B6DB61` | `5DB7EF` | `A4CD5D` | `4F98E9` |
| 1 | `B6DB61` | `5DB7EF` | `A7CF5D` | `519DEA` |

### TINT-TEST-003: Biomes at two heights

- **Setup:** the biome is `plains` for `y < 64` and `dark_forest` for `y ≥ 64`, at each `x` and `z`.
  The radius is 2.
- **Result:** the client does not blend the two biomes.

| `y` of the tint position | Grass | Foliage | Dry foliage | Water |
|--------------------------|-------|---------|-------------|-------|
| 63 | `91BD59` | `77AB2F` | `A37546` | `3F76E4` |
| 64 | `507A32` | `59AE30` | `7B5334` | `3F76E4` |

- **Plant across the border:** a `tall_grass` has its lower half at `y` = 63 and its upper half at
  `y` = 64. The two halves have the colour `91BD59`. A `short_grass` at `y` = 64 has the colour
  `507A32`.

### TINT-TEST-004: Border of a swamp

- **Setup:** the biome is `plains` for `x < 0` and `swamp` for `x ≥ 0`, at each `y` and `z`. The
  radius is 2. The tint position has `z` = 16.
- **Swamp columns:** in this table, `D` is a column with the grass `4C763C`, and `L` is a column
  with the grass `6A7039`.

| `z` | `x` = 0 | `x` = 1 | `x` = 2 | `x` = 3 | `x` = 4 |
|-----|---------|---------|---------|---------|---------|
| 14 | `L` | `L` | `L` | `L` | `L` |
| 15 | `D` | `L` | `L` | `L` | `L` |
| 16 | `D` | `D` | `L` | `L` | `L` |
| 17 | `D` | `D` | `D` | `L` | `L` |
| 18 | `D` | `D` | `D` | `D` | `L` |

- **Result:**

| `x` | `plains` columns | `D` columns | `L` columns | Grass | Water |
|-----|------------------|-------------|-------------|-------|-------|
| −2 | 20 | 4 | 1 | `84AE53` | `4577CA` |
| −1 | 15 | 7 | 3 | `799F4D` | `4C78B0` |
| 0 | 10 | 9 | 6 | `6E9046` | `537997` |
| 1 | 5 | 10 | 10 | `658140` | `5A7A7D` |
| 2 | 0 | 10 | 15 | `5E723A` | `617B64` |

- **Wrong result:** a client that takes the swamp noise at the tint position gives the colour
  `75A04D` at `x` = −1. That client breaks TINT-BLD-001, step 2.
- **Radius 0:** the grass at `x` = 1 is `4C763C`, and the grass at `x` = 2 is `6A7039`.

### TINT-TEST-005: Chunk that the client does not hold

- **Setup:** the client holds the chunk `(0, 0)`, and its biome is `cherry_grove` at each block. The
  client does not hold the chunk `(1, 0)`. The radius is 2. The tint position has `z` = 8.
- **Result:** the columns with `x` ≥ 16 give the biome `minecraft:plains`.

| `x` | Columns that are not held | Grass | Water |
|-----|---------------------------|-------|-------|
| 13 | 0 | `B6DB61` | `5DB7EF` |
| 14 | 5 | `AED55F` | `57AAEC` |
| 15 | 10 | `A7CF5D` | `519DEA` |

---

## 8. Experiments

`tools/vanilla-oracle/README.md`, sections "Biome tint" and "Client frames", states how to run the
experiments. No experiment opens a window.

### TINT-EXP-01: Colours without a world

- **Confirms:** TINT-BLK-001, TINT-BLK-002, TINT-POS-001, TINT-BLD-001 to TINT-BLD-003,
  TINT-COL-001 to TINT-COL-003.
- **Setup:** the task `dumpBiomeTint` runs the colour code, the options and the chunk storage of the
  client. It uses the vanilla data pack and the vanilla resource pack. No server and no window run.
  The chunks hold biomes that the task selects.
- **Steps:**
  1. Record the tint colour of each tinted block state and each tint index at the radius 0. Use a
     world of `plains`, a world of `cherry_grove`, and a world with a border at `y` = 64.
  2. Record the default and the accepted values of the option.
  3. For each biome, record the four biome colours at the column `(0, 0)`.
  4. For `swamp`, record the noise and the grass on a grid with the step 7, and at the columns of
     TINT-COL-003.
  5. Record the blended colours of TINT-TEST-001 to TINT-TEST-005.
  6. Record the blended colours at the heights next to the lowest and the highest block of the
     world.
- **Result:** `biome_tint.json`.

### TINT-EXP-02: Colours of a border in the client

- **Confirms:** TINT-BLK-001, TINT-POS-001, TINT-BLD-001, TINT-WAT-001, TINT-WAT-002, TINT-CHG-002.
- **Setup:** the scenes `biome_border`, `biome_heights` and `biome_swamp` of
  `tools/scenes-biome-tint/`. `fillbiome` makes the biomes in a flat world.
- **Steps:**
  1. Put a row of `grass_block`, of `oak_leaves` and of water across the border. Put glass against
     one side of the water.
  2. Put a `tall_grass`, a `sugar_cane`, leaves and two cells of water across the border between two
     heights.
  3. Record the tint colour of each face that the client puts in the mesh of a section.
  4. Repeat step 3 with the radius 0 and with the radius 7.
  5. Change the blocks next to the grass, and repeat step 3.
  6. Put the camera in the water of each biome. Record the colour of the image over the view.
- **Result:** `biome_border.tints.json`, `biome_heights.tints.json` and `biome_swamp.tints.json`.

### TINT-EXP-03: Changes in the client

- **Confirms:** TINT-BLD-002, TINT-BLD-003, TINT-CHG-001.
- **Setup:** the scenes `biome_changes` and `biome_presets` of `tools/scenes-biome-tint/`.
- **Steps:**
  1. Put a row of `grass_block` across a chunk border. Record the tint colours after each step
     below.
  2. Change the biome of one chunk with `fillbiome`.
  3. Send this chunk again with another biome.
  4. Use the chord F3 + A.
  5. Remove the chunk from the client. Then change its biome with `fillbiome`, and then send it
     again.
  6. Add a resource pack with another `grass.png`, and then remove the pack.
  7. Move the camera to chunks that the client does not hold. For the first image of each section,
     record if the client holds the eight chunks around it.
  8. Select each graphics preset. Record the radius and the tint colours.
- **Result:** `biome_changes.tints.json` and `biome_presets.tints.json`.

## 9. Intentional deviations

### TINT-DEV-001: A chunk without all its neighbours keeps its last colours

- **Rule:** TINT-CHG-001.
- **Reference:** the rule has no exception for such a chunk.
- **Behavior:** mcrs holds a chunk but does not hold one of its eight neighbours. That chunk keeps
  its last colours until the neighbour arrives.
- **Visible to the client:** yes, only in a chunk without all its neighbours.
- **Test:** a differential test compares such a chunk only after its eight neighbours arrive.

## 10. Known vanilla quirks

None.

## 11. Unresolved

None.
