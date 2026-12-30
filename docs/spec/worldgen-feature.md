# Feature placement: the soil and the update shape of a tree, the randomized integer provider and the bounds of a placement

Version: see `assets/minecraft/version.json`.

This document states what a tree feature places below its trunk, what it does after it placed its
blocks, and how the block state
provider `minecraft:randomized_int` chooses a state. It also states the result of a write outside
the vertical extent, and of a read or a write outside the placement area. It states the value of a
biome read. It does not state the
shape of a trunk or of foliage, the selection of positions, or the order of features in a step.

## 0. Conventions

### 0.1 Terms

- **Tree feature**: a configured feature of the type `minecraft:tree`.
- **Root cell**, **trunk cell**, **foliage cell**, **decoration cell**: a position at which the
  tree feature placed a block through its root placer, trunk placer, foliage placer or tree
  decorator. A position that the tree feature skips is not a cell. A position that a placer sets
  two times is one cell.
- **Soil cell**: a trunk cell below the lowest log of a trunk (FEA-TRE-004).
- **Bounds**: the smallest box that holds each root cell, trunk cell, foliage cell and decoration
  cell.
- **Update shape**: a set of positions inside the bounds. The positions are cells of the bounds.
- **Leaf distance**: the integer property `distance` of a block state. A block state that has no
  such property has no leaf distance. A block with the block tag `minecraft:prevents_nearby_leaf_decay`
  has the leaf distance 0 for this document.
- **Shape update**: the call that gives a block state the change of a neighbour, in a direction.
  It returns a new state of the block. A leaf block returns its own state, and can schedule a tick.
- **Property range**: the integers from the lowest to the highest value of an integer property.
- **Vertical extent**: the `y` values from `min_y` to `min_y + height − 1`. `min_y` and `height`
  are the fields of the dimension type.
- **Column**, **distance**: as `generation-stages.md`, section 0.1, defines them.
- **Placement**: the work of one placed feature in the step `minecraft:features` of one column, at
  each position that its placement modifiers give. That column is the **placement column**.
- **Placement area**: the positions whose `x` and `z` are in a column within 1 of the placement
  column. The `y` of such a position can be outside the vertical extent.
- **Support shape**, **full test**, **center test**, **can stay**: as `block-support.md`, sections
  0.1 and 1, defines them.

### 0.2 Provenance and confidence

The labels of `registry.md`, section 0.3, apply. The kinds of rule are those of `README.md`,
section "Semantics, not accidents".

### 0.3 ID prefixes

| Prefix | Subject |
|--------|---------|
| `FEA-TRE` | the soil cells and the update shape of a tree |
| `FEA-BSP` | block state providers |
| `FEA-BND` | the bounds of a placement |
| `FEA-SRV` | the survival test and the face test of a feature |
| `FEA-DEV` | intentional deviations of this document |

---

## 1. Tree

### FEA-TRE-001: The update shape after a tree is placed

- **Observer:** a player and a save file. The result decides which blocks of a new tree and of its
  neighbours get a shape update, and which scheduled ticks the column holds.
- **Behavior:** the tree feature runs these steps when it has placed at least one trunk cell or
  one foliage cell:
  1. Run the tree decorators. Each decorator can add decoration cells.
  2. Make the bounds, and an empty update shape.
  3. Add each trunk cell, each decoration cell and each root cell to the update shape.
  4. Run the leaf pass of FEA-TRE-002.
  5. Add each foliage cell that the update shape does not hold to the update shape.
  6. Run the edge pass of FEA-TRE-003.
- A tree feature with no trunk cell and no foliage cell reports failure, and it runs none of these steps.
- Step 5 is the rule of this section. A foliage cell that the leaf pass did not reach is part of
  the update shape, as each other foliage cell is.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium.

### FEA-TRE-002: The leaf pass

- **Observer:** a player. The leaf distance of a leaf block decides when the block decays.
- **Behavior:** the leaf pass starts with the trunk cells at the level 0. For a position `P` at the
  level `d`, it looks at each of the six neighbours `N` of `P`:
  - It skips `N` when `N` is outside the bounds, or when the update shape holds `N`.
  - Let `e` be the leaf distance of the block state at `N`. It skips `N` when `N` has no leaf
    distance.
  - It skips `N` when `e` is less than `d + 1`.
  - Else it sets the property `distance` of `N` to `d + 1`, and adds `N` to the update shape.
    It sets the block without a shape update. When `d + 2` is less than 7, it puts `N` on the
    level `d + 1`.
- The pass handles the level `d` fully before the level `d + 1`. The order inside a level does not
  change the result.
- The root cells and the decoration cells are not start positions of the pass.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium.

### FEA-TRE-003: The edge pass

- **Observer:** a player and a save file. A shape update of a leaf block schedules ticks, and a
  shape update of a neighbour can change that neighbour.
- **Behavior:** a face is a pair of positions `(c, n)`, where `c` is in the update shape, `n` is a
  neighbour of `c` in one of the six directions, and the update shape does not hold `n`. `n` can
  be outside the bounds. For each face, in an order that this document does not state:
  1. Let `s` be the block state at `c`, and let `t` be the block state at `n`. Give `s` the shape
     update of the neighbour `n` in the direction from `c` to `n`. Let `s'` be the result.
  2. When `s'` is not `s`, set the block at `c` to `s'`. The set sends the block to clients, and
     causes no other update.
  3. Give `t` the shape update of the neighbour `c` in the opposite direction, with the state `s'`.
     Let `t'` be the result.
  4. When `t'` is not `t`, set the block at `n` to `t'`, in the same way as in step 2.
- A leaf block does not change its state in a shape update. In step 1 and in step 3 it does these
  things:
  - When the leaf block is waterlogged, it schedules a fluid tick of water.
  - When its property `distance` is not the leaf distance of the neighbour plus 1, it schedules a
    block tick of itself with the delay 1. A neighbour with no leaf distance has the leaf distance 7
    for this test.
- Thus a foliage cell of FEA-TRE-001, step 5, gets these ticks on each face that the update shape
  does not hold.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. The order of the faces is
unspecified, and a parity test must not compare it.

### FEA-TRE-004: The soil cells below a trunk

- **Observer:** a player and a save file. The block below a trunk changes, and the decorations of
  the ground get other positions.
- **Inputs:** the field `below_trunk_provider` of the tree feature. It is a block state provider. The
  origin of the tree is the position of its lowest log.
- **Behavior:** the trunk placer handles each soil position before it places the first log. The type
  of the trunk placer gives the soil positions:

| Trunk placer | Soil positions |
|--------------|----------------|
| `minecraft:straight_trunk_placer` | one below each log of the lowest row. The row is a square, and `trunk_width` is its side. The default of `trunk_width` is 1. |
| `minecraft:fancy_trunk_placer`, `minecraft:forking_trunk_placer`, `minecraft:bending_trunk_placer`, `minecraft:cherry_trunk_placer`, `minecraft:poplar_trunk_placer` | one below the origin |
| `minecraft:dark_oak_trunk_placer`, `minecraft:giant_trunk_placer`, `minecraft:mega_jungle_trunk_placer` | four: one below the origin, and its neighbours at x + 1, at z + 1, and at x + 1 and z + 1 |
| `minecraft:upwards_branching_trunk_placer` | none |

- When the provider gives a state for a soil position, the trunk placer sets that state there. The
  position is then a trunk cell. When the provider gives no state, the block stays, and the position
  is not a cell.
- A soil cell is a trunk cell for each later step: for each tree decorator, for the update shape and
  for the leaf pass. Thus the lowest trunk cell of a tree with a soil cell is one below its lowest
  log.
- The decorator `minecraft:place_on_ground` uses the lowest trunk cells of a tree with no root cell. The
  y of these cells is the middle y of its tries. The block that it places is one above the position
  of a try.
- The decorators and the later trees of the same placed feature take their random numbers from one
  sequence. Thus a soil cell that is not a trunk cell for a decorator changes each later tree of the column.

| Tree feature | Floor below the lowest log | Result |
|--------------|----------------------------|--------|
| `minecraft:oak` | `minecraft:grass_block` | one `minecraft:dirt` below the trunk |
| `minecraft:dark_oak` | `minecraft:grass_block` | four `minecraft:dirt` |
| `minecraft:azalea_tree` | `minecraft:grass_block` | one `minecraft:rooted_dirt` |
| `minecraft:mangrove` | `minecraft:grass_block` | the floor stays |
| a tree with `minecraft:place_on_ground` of `height` 0 | `minecraft:grass_block` | its decorations are on the floor |
| the same tree | `minecraft:podzol` | the floor stays, and no decoration is on it |

The provider `minecraft:soil_beneath_tree` of the vanilla data pack gives `minecraft:dirt`. It gives no
state for a block of the block tag `minecraft:cannot_replace_below_tree_trunk`.
`minecraft:grass_block` is not in that tag. `minecraft:podzol` and `minecraft:dirt` are in it.

Provenance: `source_suggested_black_box_confirmed` by
`tools/vanilla-server/experiments/tree-soil/queries.commands` with FEA-E3, and by FEA-E1 for the
soil. Kind: semantic. Confidence: high.

---

## 2. Block state providers

### FEA-BSP-001: The provider `minecraft:randomized_int`

- **Observer:** a data pack and a player. A data pack gives the provider wrong values, and the
  player sees the block that is placed.
- **Inputs:** the fields `source` (a block state provider), `property` (a string) and `values` (an
  integer provider).
- **Behavior:** the provider answers a request for a state in these steps:
  1. Ask `source` for a state `S`.
  2. When `S` has no integer property with the name `property`, answer `S`.
  3. Let `low` and `high` be the lowest and the highest value that `values` can give. When one of
     the integers from `low` to `high` is outside the property range, log an error and answer `S`.
  4. Else sample one integer from `values`, and answer `S` with the property set to that integer.
- The provider draws a random value from `values` only in step 4. A step 2 answer and a step 3
  answer draw nothing from `values`.
- The check of step 3 runs for each request that reaches it. A wrong range gives no load error.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium.

Note: the providers of the game keep their values inside the property range. The result for the
data of the game does not change.

---

## 3. The bounds of a placement

### FEA-BND-001: A block write outside the vertical extent

- **Observer:** a player and a data pack. A dimension type with a small `height` uses the same
  placed features, and a feature can reach above the top or below the bottom.
- **Behavior:** a placement sets a block at a position in the placement area whose `y` is outside
  the vertical extent. Then:
  - The column does not change. The write leaves no block, no block entity and no other record.
  - The placement reports no error.
  - The feature continues as after a write that changes a block. Its later random draws are the
    same. A tree feature keeps the position as a cell.
- A read of a block at a position in the placement area whose `y` is outside the vertical extent
  gives `minecraft:void_air`, with no fluid. This state is not `minecraft:air`. Thus a predicate
  `minecraft:matching_blocks` with only `minecraft:air` fails there.
- FEA-BND-004 states a write outside the placement area.

Provenance: `source_suggested_black_box_confirmed` by FEA-E1. Kind: semantic. Confidence: medium.
FEA-E1 does not observe the random draws or the cells of a tree. FEA-DEV-002 records the
difference from the game.

### FEA-BND-002: A scheduled tick outside the vertical extent

- **Observer:** a player and a save file.
- **Behavior:** a placement schedules a block tick or a fluid tick at a position in the placement
  area whose `y` is outside the vertical extent. Then:
  - The tick changes no block and no fluid, at any time.
  - The placement reports no error.
- The column can keep the tick and save it. When such a tick runs, it reads `minecraft:void_air`
  and has no effect, as `block-simulation.md`, SIM-SCH-005, states for a live dimension.

Provenance: `source_suggested_black_box_confirmed` by FEA-E1. FEA-E1 does not observe a fluid tick
below the bottom. Kind: semantic. The retention of the tick is unspecified, and a parity test must
not compare it. Confidence: medium.

### FEA-BND-003: A read outside the placement area

- **Observer:** a data pack and a user of the library. The placed features of the game read only
  in the placement area. A feature of a data pack can read farther.
- **Behavior:** a placement reads at a position outside the placement area. The value depends only
  on the seed, the data pack and the position. The rule applies at each `y`:

| Read | Value |
|------|-------|
| a block | `minecraft:air`, with no fluid |
| a heightmap, of each type | `min_y`, the value of a block column with only air (`heightmap.md`, HM-003) |

- The placement continues with these values.
- The read reports no error. The placement records nothing for it, and FEA-BND-005 does not count
  it.
- A read in the placement area is not such a read. FEA-BND-006 states why each column of the
  placement area has content.
- A biome read is not such a read. FEA-BND-007 states its value.

Provenance: `design` for the values. `design` for the absence of an error: the owner decided that a
read gives no error. Kind: deviation. Confidence: medium. FEA-DEV-003 records the difference from
the game.

### FEA-BND-004: A write outside the placement area

- **Observer:** a data pack and a user of the library. The placed features of the game write only
  in the placement area. A feature of a data pack can write farther.
- **Behavior:** a placement sets a block or schedules a tick at a position outside the placement
  area. Then:
  - No column changes. The write leaves no block, no block entity, no tick and no other record.
  - The feature continues as after a write that changes a block. Its later random draws are the
    same.
  - The placement reports an error by FEA-BND-005.

Provenance: `source_suggested` for a block. `design` for a tick. Kind: semantic for a block,
deviation for a tick. Confidence: medium. FEA-DEV-004 records the difference from the game.

### FEA-BND-005: The error of a placement

- **Observer:** a user of the library.
- **Behavior:** a placement that makes one or more writes of FEA-BND-004 reports one error.
- The error names the placed feature and the position of the first such write.
- A write of FEA-BND-001 or FEA-BND-002 is not such a write. It gives no error.
- A read gives no error, and the placement records no read. This applies to a read of FEA-BND-003,
  a read in the placement area (FEA-BND-006) and a biome read (FEA-BND-007).

Provenance: `design`. Kind: deviation. Confidence: medium. FEA-DEV-004 records the difference from
the game.

### FEA-BND-006: Each column of the placement area has content

- **Observer:** a user of the library. A block read or a heightmap read in the placement area never
  gives a value of FEA-BND-003.
- **Behavior:** before the step `minecraft:features` of the placement column starts, each column of
  the placement area is at `minecraft:terrain` or a later status (`generation-stages.md`,
  GEN-STG-002). The step reads the stage data of each such column for `minecraft:terrain`:
  - Below `minecraft:full`, that stage data stays until the step completes (GEN-STG-006). When
    the world generator released it before, it makes it again before the step starts (GEN-STG-008
    and GEN-STG-010).
  - At `minecraft:full`, that stage data is the current content of the column (GEN-STG-005).
- Thus a block read or a heightmap read at a position in the placement area always finds the
  content of its column:
  - At a `y` in the vertical extent, the value is that of GEN-STG-009.
  - At a `y` outside the vertical extent, FEA-BND-001 states the block. A heightmap read has no `y`.
- A read in the placement area of a column with no content cannot occur. This document gives no
  value for it.

Provenance: `source_suggested_black_box_confirmed` for the status of the columns, by GEN-E1 through
the row of `minecraft:features` with `minecraft:terrain` in GEN-STG-002. `design` for the stage data
that stays or that the world generator makes again (GEN-STG-006, GEN-STG-008 and GEN-STG-010).
The game never runs the step with an absent column in the area. Thus no experiment can show such
a read. Kind: semantic. Confidence: medium. FEA-DEV-003 records the result in the game when a
column is absent.

### FEA-BND-007: A biome read

- **Observer:** a data pack and a player. A placement modifier `minecraft:biome` reads the biome at
  each position. Another biome can give other blocks.
- **Behavior:** a placement reads the biome at the position `p`. The value is one function of the
  seed, the data pack and `p`. The same function applies in the placement area and outside it:
  1. Clamp the `y` of `p` to the vertical extent.
  2. The value is the stored biome at that position that its column gets at the status
     `minecraft:biomes` (`section-biomes.md`, BIO-SEC-002 to BIO-SEC-004).
- These rules make the stored biome only from source biomes. Thus the value needs no column of
  `p`, and it does not depend on whether the server holds that column.
- A change of the biomes of a column after its generation does not change the value.
- The read reports no error. It is not a read of FEA-BND-003.
- The zoom of BIO-SEC-008 for a position with no held chunk does not apply to a placement.

Provenance: `source_suggested` for the value in the placement area, as BIO-SEC-008 states for a
held chunk. `design` for the value outside the placement area. Kind: semantic in the placement area,
deviation outside it and for a changed column. Confidence: medium. FEA-DEV-005 records the
difference from the game.

## 4. The survival test and the face test of a feature

### FEA-SRV-001: A feature places a block only where the block can stay

- **Observer:** a player and a data pack. The result decides where a feature puts a plant, a
  sea pickle or a crystal.
- **Behavior:** the feature `minecraft:simple_block` and the block predicate
  `minecraft:would_survive` use the survival rule of the block, as `block-support.md` states it.
  The survival rule is the support predicate of the corpus, or a code rule of the block
  (`block-support.md`, SUP-CODE-001). A feature asks the same survival rule in both cases. The same
  states at the positions that the rule reads give the same result in a feature and in a shape
  update.
  - When the block of `minecraft:simple_block` cannot stay at the position, the feature puts
    nothing there and reports failure.
  - Each face test of a survival rule reads the shape that `block-support.md` names for that
    block. Most rules read the support shape. The center test also reads the support shape. The
    snow layer reads the collision shape (SUP-SNOW-001). The sea pickle reads both shapes, with a
    code rule (SUP-PICKLE-001).
  - The rule of `minecraft:fire` is the survival of `block-simulation.md`, SIM-FIRE-003. It is a
    code rule (SUP-FIRE-001). It reads the ignite odds of the six neighbours from the corpus
    component `minecraft:flammable`.
  - A leaf of the rule at P reads the state at P before the placement, not the placed state
    (`block-support.md`, SUP-PRED-004). This applies to `spore_blossom`, `tall_seagrass`,
    `small_dripleaf` and `lily_pad`.
- Thus a feature does not put `minecraft:ice_crystal` with `facing` `up` on leaves, because the
  support shape of leaves is empty. It puts it on a snow layer of 8 layers, because the support
  shape of that state is the full block.
- Thus a feature does not put `spore_blossom` at a position that holds water. A feature can put
  `small_dripleaf` with `waterlogged` false at a water source on `dirt`, by condition 2 of
  SUP-DRIPLEAF-001. The plant then cannot stay, and the next shape update that reaches it removes it.

Provenance: `source_suggested_black_box_confirmed` by FEA-E2, group C, and `block-support.md`,
E11. `source_suggested` for the reads at P and for fire. Kind: semantic. Confidence: high.

### FEA-SRV-002: The block predicate `minecraft:has_sturdy_face`

- **Observer:** a data pack and a player. A placement modifier `minecraft:block_predicate_filter`
  with this predicate decides if a feature places its blocks.
- **Inputs:** the fields `offset` and `direction` (`registry-fields.md`, REG-FLD-322).
- **Behavior:** the predicate is true when the face `direction` of the support shape of the state at
  the offset passes the full test (`block-support.md`, SUP-FACE-001 and SUP-FACE-002).
- The predicate does not read the outline shape of the state. It reads the collision shape only
  when the support shape is the collision shape (SUP-FACE-002).
- Examples for `direction` `up`:

  | State at the offset | Result | Reason |
  |---------------------|--------|--------|
  | `cobblestone` | true | the support shape is the full block |
  | `snow` with `layers` 8 | true | the support shape is the full block; the collision shape has the height 14 sixteenths |
  | `oak_leaves` | false | the support shape is empty; the collision shape is the full block |
  | `powder_snow` | false | the support shape is empty; the outline shape is the full block |

Provenance: `source_suggested_black_box_confirmed` by FEA-E2, group B. Kind: semantic. Confidence:
high.

### FEA-SRV-003: A tall plant in the feature `minecraft:simple_block`

- **Observer:** a player and a data pack.
- **Behavior:** the block of `minecraft:simple_block` is a tall plant (`block-support.md`,
  SUP-VEG-002), and its `lower` part can stay at P. Then the feature also tests P + U:
  - When P + U holds air, or a replaceable state with the same fluid as the `lower` state, the
    feature sets the `lower` part at P and the `upper` part at P + U.
  - If not, the feature puts nothing and reports failure.
- The feature does not test the survival rule of the `upper` part.
- Thus `tall_seagrass` goes into water at P + U, because water is replaceable and has the fluid of
  the plant. `small_dripleaf` with `waterlogged` false does not go below water at P + U.

Provenance: `source_suggested`. Kind: semantic. Confidence: high.

### FEA-SRV-004: The feature `minecraft:block_column`

- **Observer:** a player and a data pack.
- **Behavior:** the feature `minecraft:block_column` does not test the survival rule of the blocks
  that it places. A placement modifier can test the rule, for example
  `minecraft:block_predicate_filter` with `minecraft:would_survive`. Such a modifier tests only the
  position that it names.
- Thus the placed features of `cactus` and `sugar_cane` test the survival rule only at the first
  block of the column. A higher `cactus` of the column can be next to a solid block. It stays until
  a shape update reaches it (`block-support.md`, SUP-CACTUS-001).

Provenance: `source_suggested`. Kind: semantic. Confidence: high.

### FEA-SRV-005: The feature `minecraft:block_pile`

- **Observer:** a player and a data pack. The placed feature `minecraft:pile_snow` puts snow layers
  with this feature.
- **Behavior:** the feature `minecraft:block_pile` puts its state at a position P only when both of
  these conditions are true:
  1. P holds air.
  2. The top face of the support shape at P + D passes the full test. Or the block at P + D is
     `dirt_path`, and a random boolean draw gives true.
- The feature does not test the survival rule of the block that it puts.
- Thus a snow layer of this feature can stand on `dirt_path`, where it cannot stay by SUP-SNOW-001.
  It does not stand on leaves, where it can stay by SUP-SNOW-001.
- The draw of condition 2 occurs only when the block at P + D is `dirt_path`.

Provenance: `source_suggested`. Kind: semantic. Confidence: high.

---

## Experiments

Each experiment runs the server jar that `tools/vanilla-server/run.sh fetch` gets, with a new
world, the seed `42` and no player. The property `pause-when-empty-seconds` is 0. The script
`tools/vanilla-server/experiments/feature-bounds/make_pack.py` writes the data pack
`feature-bounds`. Run it as
`python3 -I tools/vanilla-server/experiments/feature-bounds/make_pack.py <root> <folder>`.

The pack adds the dimension `t:low`. Its dimension type has `min_y` 0 and `height` 48, thus the
top is y 47. The terrain is `minecraft:grass_block` at y 40 over `minecraft:stone`. The biome
`t:low` has only the placed features of the table. In a column with the north-west corner
(`x0`, `z0`), they put these blocks:

| Placed feature | Position | Content |
|----------------|----------|---------|
| `t:tree` | (`x0`, 41, `z0`) | A tree with `minecraft:straight_trunk_placer` (`base_height` 6, no random height) and `minecraft:blob_foliage_placer` (`radius` 4, `height` 3, `offset` 3). The trunk is at y 41 to 46. The foliage rows are at y 47 to 50. Only the lowest row, at y 47, is in the vertical extent. That row has the radius 3 and no corner cells. |
| `t:read_top_void_air` | (`x0` + 8, 44, `z0` + 8) | `minecraft:gold_block` when the block at (`x0`, 50, `z0`) is `minecraft:void_air` |
| `t:read_top_air` | (`x0` + 6, 44, `z0` + 6) | `minecraft:diamond_block` when the block at (`x0`, 50, `z0`) is `minecraft:air` |
| `t:read_bottom_void_air` | (`x0` + 10, 10, `z0` + 10) | `minecraft:emerald_block` when the block at (`x0`, −3, `z0`) is `minecraft:void_air` |
| `t:read_bottom_air` | (`x0` + 12, 10, `z0` + 12) | `minecraft:lapis_block` when the block at (`x0`, −3, `z0`) is `minecraft:air` |
| `t:write_top_sand` | (`x0` + 4, 48, `z0` + 4) | A `minecraft:simple_block` with `minecraft:sand` and `schedule_tick`. It sets the sand, and then it schedules a block tick at its position, for the block that it reads back there. |
| `t:write_bottom_sand` | (`x0` + 2, −1, `z0` + 2) | The same feature |
| `t:control_sand` | (`x0` + 14, 45, `z0` + 14) | The same feature, in the vertical extent |
| `t:write_top_spring` | (`x0` + 7, 48, `z0` + 7) | A `minecraft:spring_feature` with a water source. Its `valid_blocks` are `minecraft:void_air` and `minecraft:air`, with `rock_count` 5 and `hole_count` 5. It sets the water and schedules a fluid tick at its position. |
| `t:control_spring` | (`x0` + 13, 45, `z0` + 2) | The same spring, in the vertical extent |
| `t:write_top_chest` | (`x0` + 5, 49, `z0` + 5) | `minecraft:chest` |
| `t:write_bottom_chest` | (`x0` + 3, −1, `z0` + 3) | `minecraft:chest` |

| Experiment | Rules | Steps | Result |
|------------|-------|-------|--------|
| FEA-E1 | FEA-BND-001, FEA-BND-002 | Put the pack `feature-bounds` in the folder `datapacks` of the world. Start the server. Send the lines of `tools/vanilla-server/experiments/feature-bounds/queries.commands` to the console. Wait 10 seconds after the line with `forceload`. | Each test passes. In the column at `x0` = 16, `z0` = 16, `minecraft:dirt` is at y 40 and `minecraft:oak_log` is at y 41 and y 46. `minecraft:oak_leaves` is at (16, 47, 16), (19, 47, 16), (16, 47, 19) and (18, 47, 18). Air is at (19, 47, 19), (20, 47, 16), (16, 46, 19) and (16, 45, 19). Thus the tree is cut at the top, and it does not move down. The gold block and the emerald block are present. The diamond block and the lapis block are not present. The read at (16, 50, 16) is at a foliage cell of the tree. The control sand falls to (30, 41, 30), and (30, 45, 30) is air. Below the sand above the top, (20, 47, 20) and (20, 41, 20) are air. The control spring puts water at (29, 45, 18) and (29, 41, 18). Below the spring above the top, (23, 47, 23) and (23, 41, 23) are air. The log has no error. FEA-DEV-002 states the warnings for the chests. |
| FEA-E2 | FEA-SRV-001, FEA-SRV-002 | Use a new flat world with the pack of `tools/vanilla-server/experiments/sturdy-faces/make_pack.py`. Send the lines of `tools/vanilla-server/experiments/sturdy-faces/queries.commands` to the console. Group B runs `place feature t:sturdy_up` over a base. Group C runs `place feature t:pickle` over a base. | Group B places `minecraft:gold_block` over `cobblestone` and over `snow` with `layers` 8. It fails over `oak_leaves` and over `powder_snow`. Group C places `minecraft:sea_pickle` over `snow` with `layers` 8 and over `oak_leaves`. It fails over `snow` with `layers` 7. |
| FEA-E3 | FEA-TRE-004 | Use a new flat world with the pack of `tools/vanilla-server/experiments/tree-soil/make_pack.py`. Send the lines of `tools/vanilla-server/experiments/tree-soil/queries.commands` to the console. Group A places one tree of each type of trunk placer on a floor of `minecraft:grass_block`. It counts the soil blocks in the floor. Group B places a tree with `minecraft:place_on_ground` of `height` 0 on grass and on podzol. It counts the decorations at one above the floor. | The count is 1 for `oak`, `fancy_oak`, `acacia`, `cherry`, `orange_poplar` and `azalea_tree`. It is 4 for the straight trunk with `trunk_width` 2, for the giant trunk, for `dark_oak` and for `mega_jungle_tree`. It is 0 for `mangrove`. On grass, 80 decorations are in the square of radius 4. On podzol, no decoration is there, and the floor has no `minecraft:dirt`. |

---

## Unresolved

- Which positions must be free before a huge mushroom grows? In the game, a huge red mushroom can
  grow where other blocks are in the radius of its cap. Its stem probably needs free positions, and
  its cap does not. No experiment tests the positions of the red mushroom one by one, or the brown
  mushroom.

## Intentional deviations

### FEA-DEV-001: A value far below the property range

- **Rule:** FEA-BSP-001, step 3.
- **Reference:** the check of the game finds a value above the highest value of the property, and
  a value that is 1 below the lowest value. It does not find a value that is 2 or more below the
  lowest value. The game then fails when it sets such a value.
- **Reason:** a player expects the state of the source in each case where the range does not fit
  the property.
- **Visible to the client:** yes, only for a data pack with such a range. The game fails there.
- **Bug reference:** `none`.
- **Test:** a differential test does not use a range that reaches 2 or more below the lowest value
  of the property.

### FEA-DEV-002: A record at a position outside the vertical extent

- **Rule:** FEA-BND-001.
- **Reference:** the column ignores the block. A block with a block entity still leaves a
  placeholder record of a block entity at that position. A save of the column below
  `minecraft:full` holds that record. At `minecraft:full`, the game discards the record and logs a
  warning. FEA-E1 shows these warnings for a chest above the top and a chest below the bottom.
- **Reason:** the record has no block, and it has no meaning for a player.
- **Visible to the client:** no.
- **Bug reference:** `none`.
- **Test:** a differential test does not compare a block entity record outside the vertical
  extent.

### FEA-DEV-003: A read outside the placement area

- **Rule:** FEA-BND-003.
- **Reference:** a block read or a heightmap read at a distance from 2 to 8 logs an error. It gives
  the content of that column at that moment, and that content depends on the order of the steps of
  the two columns (`generation-stages.md`, GEN-DEV-004). A read at a distance of more than 8, or a
  read of a column that the game does not hold, makes the generation of the column fail.
- **Reason:** the content of a column must depend only on the seed, the data pack and the position
  (`generation-stages.md`, GEN-STG-009). An error in a data pack must not stop the generation of
  a column. The owner decided that a read gives no error.
- **Visible to the client:** yes, only for a data pack with a feature that reads outside the
  placement area.
- **Bug reference:** `none`.
- **Test:** a differential test does not use a feature that reads outside the placement area.

### FEA-DEV-004: A write outside the placement area

- **Rules:** FEA-BND-004 and FEA-BND-005.
- **Reference:** the game refuses a block write outside the placement area, and it logs an error
  for each such write. A tick at a distance from 2 to 8 goes into the far column, at the status
  that column has at that moment. A tick at a distance of more than 8 makes the generation of the
  column fail.
- **Reason:** the content of a column must depend only on the seed, the data pack and the position
  (`generation-stages.md`, GEN-STG-009). One error for each placement gives the user the same
  facts with less output.
- **Visible to the client:** yes, only for a data pack with a feature that schedules a tick
  outside the placement area.
- **Bug reference:** `none`.
- **Test:** a differential test does not use a feature that writes outside the placement area.

### FEA-DEV-005: A biome read

- **Rule:** FEA-BND-007.
- **Reference:** a biome read in the placement area gives the current stored biome of the column.
  A column at `minecraft:full` within 1 of the placement column (`generation-stages.md`,
  GEN-STG-005) can hold biomes that a command, for example `/fillbiome`, changed after its
  generation. The game then reads the changed biome. A biome read at a distance of 2 or more makes
  the generation of the column fail.
- **Reason:** during generation, the biome at a position depends only on the seed, the data pack and
  the position. mcrs does not keep a later change of the biomes of a neighbour for generation. An
  error in a data pack must not stop the generation of a column.
- **Visible to the client:** yes, only beside a full column with changed biomes, or for a data pack
  with a feature that reads a biome outside the placement area.
- **Bug reference:** `none`.
- **Test:** a differential test does not change the biomes of a column within 1 of a column that the
  world generator makes. It does not use a feature that reads a biome outside the placement area.
