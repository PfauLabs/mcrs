# Feature growth: behavioural specification

Version: see `assets/minecraft/version.json`.

This document states the growth of a block that places a world generation feature in a live
dimension. A sapling grows into a tree, a mushroom grows into a huge mushroom, and a fungus grows
into a huge fungus. Bone meal on a grass block, a moss block or a nylium block places a patch of
plants. The document states which feature each block places, the conditions of the growth, the
origin of the placement and the result when the placement fails.

`block-simulation.md` states the random ticks (SIM-RND-001, SIM-RND-002), the dimension random
(SIM-RNG-001) and the flag words of a set (SIM-SET-001). `predicates.md` states the raw brightness
(PRED-LOC-007). `arm-swing.md` states the swing of the arm at a use of bone meal. This document
refers to the rules of these documents by id.

The result of one feature in the world is outside this document. The definition of the feature in
the data pack and its feature type give that result. Other placements of a feature are also
outside this document: the `place` command, the end gateway, the dragon fight and the bonus chest.
A bone meal use that places no feature is also outside this document, for example on a crop or in
water.

## 0. Conventions

### 0.1 Terms

- **Configured feature**: an entry of the data pack registry `minecraft:worldgen/feature`. The
  directory of its files is `data/<namespace>/worldgen/feature/`.
- **Placed feature**: an entry of the data pack registry `minecraft:worldgen/placed_feature`. It
  names a configured feature and holds a list of placement modifiers.
- **Feature placement**: one placement of a configured feature or of a placed feature at an
  origin in a live dimension (GRO-PLC-001). It has the result success or failure.
- **Growth source**: a block of the table of GRO-SRC-001.
- **Bone meal use**: one use of the item `minecraft:bone_meal` on a block position, by a player or
  by a dispenser (GRO-BML-001).
- **Target**: the block position of a bone meal use.
- **Valid target**: a target that meets the condition of its block in GRO-BML-002.
- **Roll**: the test of a bone meal use that decides if the action of the block occurs
  (GRO-BML-002).
- **Sapling**: a block of the table of GRO-TRE-001 that has the property `stage`. The block
  `mangrove_propagule` is a sapling. The blocks `azalea` and `flowering_azalea` are not saplings.
- **Growth step**: the action of GRO-SAP-002.
- **Tree set**: the data of GRO-TRE-001 for one block. It has a normal list, a big list, a flower
  list and a shortest tree.
- **Normal list**, **big list**, **flower list**: three weighted lists of configured features. A
  draw from a list selects one entry. The probability of an entry is its weight divided by the sum
  of the weights.
- **Shortest tree**: one configured feature of a tree set, or none. Its trunk base height is the
  field `trunk_placer.base_height` of its definition.
- **Square**: four positions at one height, `(x, z)`, `(x + 1, z)`, `(x, z + 1)` and
  `(x + 1, z + 1)`. The **corner** of the square is `(x, z)`: the position with the smallest `x`
  and the smallest `z`.
- **Near flowers**: a property of a position (GRO-TRE-003).
- **Air**: a block state of `minecraft:air`, `minecraft:cave_air` or `minecraft:void_air`.
- **Inside the build height**: a position whose `y` is from the minimum `y` of the dimension to
  the minimum `y` plus the height of the dimension, minus 1.
- **Raw brightness**: as PRED-LOC-007 defines it.
- **Dimension random**: as `block-simulation.md` defines it.
- **Flags 2**, **flags 3**, **flags 260**, **flags 818**: a set with this flag word, as SIM-SET-001
  defines it.

### 0.2 Provenance and confidence

The labels of `registry.md`, section 0.3, apply. The kinds of rule are those of `README.md`,
section "Semantics, not accidents". A rule that an experiment confirms names the experiment of the
section "Experiments".

### 0.3 Artefacts cited

- The data pack of the game, `data/minecraft/`: the configured features under `worldgen/feature/`,
  the placed feature `worldgen/placed_feature/grass_bonemeal.json`, the biomes under
  `worldgen/biome/`, the block tag `minecraft:flowers` and the configured feature tag
  `minecraft:can_spawn_from_bone_meal`.
- `assets/mcrs/reports/registries.json`: the game rule `minecraft:random_tick_speed`, and the
  feature types of the registry `minecraft:worldgen/feature_type`.
- `assets/mcrs/reports/packets.json`: the play clientbound packet `minecraft:level_event`.

### 0.4 ID prefixes

| Prefix | Subject |
|--------|---------|
| `GRO-SRC` | the growth sources and their features |
| `GRO-PLC` | a feature placement in a live dimension |
| `GRO-SAP` | the random tick of a sapling and the growth step |
| `GRO-TRE` | the tree sets and the growth of a tree |
| `GRO-BML` | the bone meal use and the conditions of each block |
| `GRO-GRS` | the bone meal use on a grass block |

---

## 1. The growth sources

**GRO-SRC-001** (`source_suggested_black_box_confirmed` by GRO-E1 to GRO-E17, semantic, confidence
high). These blocks place a feature when they grow. No other block places a feature when it grows.
The ids are configured features, except `minecraft:grass_bonemeal`, which is a placed feature.

| Block | Trigger | Feature | Origin |
|-------|---------|---------|--------|
| each sapling except `mangrove_propagule` | random tick (GRO-SAP-001), bone meal | the tree set of the block (GRO-TRE-001) | the sapling, or the corner of a square (GRO-TRE-002) |
| `mangrove_propagule` | random tick (GRO-SAP-003), bone meal | the tree set of the block | the propagule |
| `azalea`, `flowering_azalea` | bone meal | the tree set of the block | the block |
| `brown_mushroom` | bone meal | `huge_brown_mushroom` | the mushroom |
| `red_mushroom` | bone meal | `huge_red_mushroom` | the mushroom |
| `crimson_fungus` | bone meal | `crimson_fungus_planted` | the fungus |
| `warped_fungus` | bone meal | `warped_fungus_planted` | the fungus |
| `moss_block` | bone meal | `moss_patch_bonemeal` | the position above |
| `pale_moss_block` | bone meal | `pale_moss_patch_bonemeal` | the position above |
| `crimson_nylium`, `warped_nylium` | bone meal | `nylium_bonemeal` | the position above |
| `grass_block` | bone meal | `grass_bonemeal`, and the bone meal flower list of a biome (GRO-GRS-002) | positions near the position above (GRO-GRS-001) |

The data pack of the game has no field that connects a block to its feature. The block definitions
and the block report do not name a feature. Thus this table is the source of the connection.

The definition of each feature in the data pack names its configured features, its feature types
and its placement modifier types. For the vanilla data pack, these are the types:

| Feature | Feature types | Placement modifier types |
|---------|---------------|--------------------------|
| each tree of GRO-TRE-001 | `tree` | none |
| `huge_brown_mushroom`, `huge_red_mushroom` | `huge_brown_mushroom`, `huge_red_mushroom` | none |
| `crimson_fungus_planted`, `warped_fungus_planted` | `huge_fungus` | none |
| `moss_patch_bonemeal`, `pale_moss_patch_bonemeal` | `vegetation_patch`, `simple_block` | none |
| `nylium_bonemeal` | `overlay`, `simple_block`, `weighted_random_selector`, `block_column`, `no_op` | `block_predicate_filter`, `count`, `offset`, `environment_scan` |
| `grass_bonemeal` and the vanilla bone meal flower features | `simple_block` | `block_predicate_filter` |

The trees use these tree decorator types: `beehive`, `alter_ground`, `trunk_vine`, `leave_vine`,
`attached_to_leaves` and `shelf_mushroom`. The mangrove trees use the root placer type
`mangrove_root_placer`.

**GRO-SRC-002** (`source_suggested`, semantic, confidence high). No biome, no season, no
dimension and no time of day changes the feature that a block of GRO-SRC-001 selects. Two
exceptions apply. A sapling near flowers can select from its flower list (GRO-TRE-002). The bone
meal flower list of GRO-GRS-002 comes from the biome at a position.

## 2. The feature placement

**GRO-PLC-001** (`source_suggested_black_box_confirmed` by GRO-E1, GRO-E6, GRO-E8, GRO-E11 and
GRO-E12, semantic, confidence high). A feature placement of an id has these steps:

1. Find the id in the registry of the loaded data packs. When the registry has no entry with the
   id, the placement does nothing and fails. The server logs no error.
2. For a configured feature, place the feature at the origin.
3. For a placed feature, apply its placement modifiers to the origin. Then place its configured
   feature at each position that the modifiers give. The placement succeeds when at least one of
   these placements succeeds.

The placement writes into the live dimension, not into a column of world generation. A placement
at an origin has the same result as a placement of the same feature at that origin in world
generation, when the random values are the same. The feature decides its success. For example, a
tree fails when it does not fit inside the build height. It also fails when the space of its field
`minimum_size` is not free.

The cited experiments show the placement and its result. The log with no error and the parity
with world generation are `source_suggested`, confidence medium.

**GRO-PLC-002** (`source_suggested`, unspecified, confidence medium). A feature placement takes its
random values from the dimension random. The random values of a placement have no exact parity with
the game. Only the distribution of the results must agree.

**GRO-PLC-003** (`source_suggested`, semantic, confidence medium). The roll and the action of a
bone meal use read the dimension at the time of the use. A random tick reads the dimension at the
time of the tick. No growth of this document waits for a later tick.

## 3. The random tick of a sapling

**GRO-SAP-001** (`source_suggested_black_box_confirmed` by GRO-E17, semantic, confidence high). When a
sapling other than `mangrove_propagule` receives a random tick, these two conditions must be true
for a growth step:

- The raw brightness at the position above the sapling is 9 or more.
- A draw of an integer from 0 to 6 from the dimension random gives 0.

Then the sapling makes one growth step. In a closed box with no light, a sapling never grows.

**GRO-SAP-002** (`source_suggested_black_box_confirmed` by GRO-E1, semantic, confidence high). A
growth step of a sapling has one of two results:

- When the property `stage` is 0, set the state with `stage` 1 at the position, with flags 260.
- When `stage` is 1, grow a tree (GRO-TRE-002).

Thus a sapling needs two growth steps to grow a tree. The change of `stage` goes to no client.
The flags 260 and the absence of a client sync are `source_suggested`, confidence medium.

**GRO-SAP-003** (`source_suggested_black_box_confirmed` by GRO-E13 and GRO-E17, semantic,
confidence medium). The block `mangrove_propagule` has the properties `hanging` and `age` (0 to 4).
When it receives a random tick, one of these results occurs:

- When `hanging` is false, and a draw of an integer from 0 to 6 gives 0, the propagule makes one
  growth step. The light does not change this result.
- When `hanging` is true and `age` is less than 4, set the state with `age` plus 1, with flags 2.
- Else, nothing occurs.

A propagule with `hanging` true never grows a tree. In a closed box with no light, a propagule
with `hanging` false grows a tree.

## 4. Trees

**GRO-TRE-001** (`source_suggested`, semantic, confidence high). Each block of this table has a
tree set. Each feature is a configured feature. The weight of an entry is in parentheses. A list
with one entry has the weight 1.

| Block | Normal list | Big list | Flower list | Shortest tree |
|-------|-------------|----------|-------------|---------------|
| `oak_sapling` | `oak` (9), `fancy_oak` (1) | empty | `oak_bees_005` (9), `fancy_oak_bees_005` (1) | `oak` |
| `spruce_sapling` | `spruce` | `mega_spruce` (1), `mega_pine` (1) | empty | `spruce` |
| `birch_sapling` | `birch` | empty | `birch_bees_005` | `birch` |
| `jungle_sapling` | `jungle_tree_no_vine` | `mega_jungle_tree` | empty | `jungle_tree_no_vine` |
| `acacia_sapling` | `acacia` | empty | empty | `acacia` |
| `cherry_sapling` | `cherry` | empty | `cherry_bees_005` | `cherry` |
| `dark_oak_sapling` | empty | `dark_oak` | empty | none |
| `pale_oak_sapling` | empty | `pale_oak_bonemeal` | empty | none |
| `poplar_sapling` | `red_poplar` (1), `orange_poplar` (1), `yellow_poplar` (1) | empty | empty | `red_poplar` |
| `mangrove_propagule` | `mangrove` (15), `tall_mangrove` (85) | empty | empty | `mangrove` |
| `azalea`, `flowering_azalea` | `azalea_tree` | empty | empty | `azalea_tree` |

**GRO-TRE-002** (`source_suggested_black_box_confirmed` by GRO-E1, GRO-E3, GRO-E4, GRO-E5, GRO-E14
and GRO-E15, semantic, confidence high). To grow a tree from a block at the position `P`, do these
steps:

1. When the big list is not empty, draw a big tree from it. Find a square of `P` (GRO-TRE-004).
   When a square is found:
   1. Remove the four blocks of the square (GRO-TRE-005).
   2. Place the big tree with the corner of the square as the origin.
   3. When the placement fails, put the four blocks back (GRO-TRE-005). The growth ends.
2. When the big list is empty, or no square is found, select a list. When the position `P` is
   near flowers and the flower list is not empty, select the flower list. Else, select the normal
   list.
3. When the selected list is empty, nothing occurs.
4. Draw a tree from the selected list. Remove the block at `P` (GRO-TRE-005).
5. Place the tree with `P` as the origin. When the placement fails, put the block back.

When the registry has no entry with the id of the big tree of step 1, go to step 2. When the
registry has no entry with the id of the tree of step 4, nothing occurs, and the block stays.

A big tree that fails does not change to a tree of the normal list. For example, four spruce
saplings in a square under a low roof stay saplings. One spruce sapling under the same roof grows
a spruce.

**GRO-TRE-003** (`source_suggested`, semantic, confidence medium). A position `P` is near flowers
when a block of the tag `minecraft:flowers` is in a box around `P`. The offsets of the box from `P`
are these:

- from −2 to 2 on `x`;
- from −1 to 1 on `y`;
- from −2 to 2 on `z`.

The box includes `P`.

**GRO-TRE-004** (`source_suggested_black_box_confirmed` by GRO-E3, semantic, confidence high). Four
squares contain a position `P = (x, y, z)`. Test the squares with these corners, in this order:
`(x, z)`, `(x, z − 1)`, `(x − 1, z)` and `(x − 1, z − 1)`. A square is found when each of its four
positions holds the same block as `P`. The values of the properties, `stage` included, have no
effect. The first square that is found is the result.

**GRO-TRE-005** (`source_suggested_black_box_confirmed` by GRO-E4, semantic, confidence medium). To
remove a block of a tree growth, set the block of its fluid at its position, with flags 818. The
block of the fluid is `water` for a waterlogged propagule, and air for each other block. To put a
block back, set the state that the growth read before the removal, with flags 260. Thus a tree that
fails leaves each sapling with its earlier state. The client sync of the removal sends the state at
the time of the sync (SIM-SET-005), and a client sees no change.

## 5. The bone meal use

**GRO-BML-001** (`source_suggested_black_box_confirmed` by GRO-E1, GRO-E2, GRO-E4 and GRO-E10,
semantic, confidence high). A bone meal use on a target has these steps:

1. When the block at the target is a growth source and the target is a valid target
   (GRO-BML-002), go to step 2. Else, this document does not apply to the use.
2. Make the roll of the block. When the roll succeeds, do the action of the block.
3. Remove one item from the stack. A player with infinite materials, for example in creative mode,
   keeps the item.
4. Send the level event 1505 at the target with the data 15, in a `minecraft:level_event`
   packet. Each player of the dimension within 64 blocks of the target receives it. The client shows the particles and plays the sound of bone meal.

A failed roll uses the item. A use on a target that is not valid does not use the item. A
dispenser with bone meal does the same steps on the position in front of it. When the target is
not valid, the dispenser fails, and the item stays in the dispenser.

**GRO-BML-002** (`source_suggested_black_box_confirmed` by GRO-E1 to GRO-E16, semantic, confidence
high). This table gives the valid target, the roll and the action for each growth source. `P` is
the target. "Above by `n`" is the position `n` blocks above `P`.

| Block | Valid target | Roll succeeds | Action |
|-------|--------------|---------------|--------|
| a sapling other than `mangrove_propagule`, whose tree set has a normal list | above by the trunk base height of the shortest tree is inside the build height | 45 % | a growth step (GRO-SAP-002) |
| `dark_oak_sapling`, `pale_oak_sapling` | a square of `P` is found (GRO-TRE-004) | 45 % | a growth step |
| `mangrove_propagule`, `hanging` false | always | 45 % | a growth step |
| `mangrove_propagule`, `hanging` true, `age` less than 4 | always | always | set the state with `age` plus 1, with flags 2 |
| `mangrove_propagule`, `hanging` true, `age` 4 | never | | |
| `azalea`, `flowering_azalea` | above by the trunk base height of `azalea_tree` plus 2 is inside the build height, and the fluid at the position above is empty | 45 % | grow a tree (GRO-TRE-002) |
| `brown_mushroom`, `red_mushroom` | the feature of the block is of the type `huge_brown_mushroom` or `huge_red_mushroom`, and above by 4 plus its `foliage_radius` is inside the build height | 40 % | GRO-BML-003 |
| `crimson_fungus` | the block below is `crimson_nylium`, and the position above is inside the build height | 40 % | place the feature with `P` as the origin |
| `warped_fungus` | the block below is `warped_nylium`, and the position above is inside the build height | 40 % | place the feature with `P` as the origin |
| `moss_block`, `pale_moss_block` | the block above is air | always | place the feature with the position above as the origin |
| `crimson_nylium`, `warped_nylium` | the block above is air, and the position above is inside the build height | always | place the feature with the position above as the origin |
| `grass_block` | the block above is air, and the position above is inside the build height | always | GRO-GRS-001 |

The field `foliage_radius` of a huge mushroom has the default value 2. In the vanilla data pack,
`huge_brown_mushroom` has 3.

The trunk base heights of the vanilla shortest trees are these:

- 2 for `mangrove`;
- 4 for `oak`, `jungle_tree_no_vine` and `azalea_tree`;
- 5 for `spruce`, `birch` and `acacia`;
- 7 for `cherry` and `red_poplar`.

The test of a valid target does not test the space for the feature. Thus a sapling under a low
roof is a valid target, and each use takes one item. A fungus does not leave its position before
the placement. The feature `crimson_fungus_planted` and the feature `warped_fungus_planted` replace
it.

**GRO-BML-003** (`source_suggested_black_box_confirmed` by GRO-E6 and GRO-E7, semantic, confidence
high). The action of a mushroom at `P` has these steps:

1. Set air at `P`, with flags 3.
2. Place the feature of the mushroom with `P` as the origin.
3. When the placement fails, set the earlier state of the mushroom at `P`, with flags 3.

The light at `P` does not change the action. A brown mushroom in full daylight grows.

**GRO-BML-004** (`source_suggested`, unspecified, confidence medium). The roll of a bone meal use
draws from the dimension random. A percentage of the table of GRO-BML-002 is the probability of a
success.

## 6. Bone meal on a grass block

**GRO-GRS-001** (`source_suggested_black_box_confirmed` by GRO-E10, semantic, confidence medium). The
action of a grass block at `G` makes 128 attempts, with the number `a` from 0 to 127. Let `A` be
the position above `G`. Each attempt has these steps:

1. Start at `A`. Do `a / 16` moves, with integer division. A move has these steps:
   1. Add an offset to the position. The `x` and `z` offsets are each −1, 0 or 1, with equal
      probability. The `y` offset is −1 with the probability 1/9, 1 with 1/9 and 0 with 7/9.
   2. When the block below the new position is not `grass_block`, the attempt ends with no effect.
   3. When the block at the new position has a full block collision shape, the attempt ends with
      no effect.
2. Read the block at the position. When it is `short_grass` and a valid target for bone meal, do
   the action of bone meal on it with the probability 1/10. This action places no feature.
3. When the block that step 2 read is air and the position is inside the build height:
   1. With the probability 1/8, select a feature of the bone meal flower list of the biome at the
      position. Each entry of the list has the same probability. Place the configured feature with
      the position as the origin. When the list is empty, nothing occurs.
   2. Else, place the placed feature `grass_bonemeal` with the position as the origin.

Attempts 0 to 15 make no move, and each of them starts at `A`. When a plant is at `A` after the
use, a second use on the same grass block is not a valid target.

**GRO-GRS-002** (`source_suggested`, semantic, confidence medium). The bone meal flower list of a
biome is a list of configured features. To make it, visit each placed feature of the field
`features` of the biome, in the order of the steps and of each step. For each placed feature, add
its configured feature to the list, and then the configured features that this feature names. The
names come from these feature types and fields, in this order:

| Feature type | Fields |
|--------------|--------|
| `overlay`, `sequence`, `simple_random_selector` | `features` |
| `weighted_random_selector` | the features of the entries of `features` |
| `random_selector` | the features of `features`, then `default` |
| `random_boolean_selector` | `feature_true`, then `feature_false` |

Each name is a placed feature, and the visit continues with it. Then keep only the configured
features of the tag `minecraft:can_spawn_from_bone_meal`. A feature that the visit reaches two times
is two entries of the list. No biome of the vanilla data pack reaches a feature two times.

For the vanilla data pack, the tag holds `flower_default`, `flower_flower_forest`, `flower_swamp`,
`flower_plain`, `flower_meadow`, `flower_cherry`, `wildflower` and `flower_pale_garden`. For
example, the list of `minecraft:plains` is `flower_plain`, and the list of `minecraft:meadow` is
`flower_meadow`, `wildflower`. The lists of 25 biomes are empty, for example of each biome of the
nether and of the end.

## Experiments

Each experiment runs the server jar that `tools/vanilla-server/run.sh fetch` gets. The world is
flat, with the seed `42`, no structures and no player. The property `pause-when-empty-seconds` is
0. The file `tools/vanilla-server/experiments/feature-growth.commands` holds the console commands
of all experiments, in one run. Send each line that does not start with `#` to the console, one
line each 0.3 seconds. Each block of the tests is at `x = 8`, `y = −60`, on a grass block. A
dispenser at `x = 7` faces the block, and holds 64 bone meal. A redstone block at `x = 6` powers
the dispenser. The game rule `random_tick_speed` is 0, except in GRO-E17.

| Experiment | Rules | Steps | Result |
|------------|-------|-------|--------|
| GRO-E1 | GRO-SAP-002, GRO-TRE-002, GRO-BML-001 | Put `oak_sapling`. Power the dispenser 20 times. | An `oak_log` is at the position of the sapling. The dispenser holds fewer than 64 and more than 44 bone meal: the uses stop when the tree is there. |
| GRO-E2 | GRO-BML-001, GRO-BML-002 | Put one `dark_oak_sapling`. Power the dispenser 20 times. | The sapling stays. The dispenser holds 64 bone meal. |
| GRO-E3 | GRO-TRE-002, GRO-TRE-004 | Put `dark_oak_sapling` in the square with the corner `(8, 40)`. Let the dispenser hit the sapling at `(8, 41)`. Power it 20 times. | A `dark_oak_log` is at each of the four positions of the square. |
| GRO-E4 | GRO-TRE-002, GRO-TRE-005, GRO-BML-001 | Put `spruce_sapling` in a square. Put a layer of `stone` 10 blocks above it. Power the dispenser 20 times. | The four saplings stay, and no `spruce_log` is in the area below the layer. The dispenser holds 44 bone meal. |
| GRO-E5 | GRO-TRE-002 | Put one `spruce_sapling` under the same layer of `stone`. Power the dispenser 20 times. | A `spruce_log` is at the position of the sapling. |
| GRO-E6 | GRO-BML-002, GRO-BML-003 | Put `brown_mushroom` in daylight. Power the dispenser 20 times. | A `mushroom_stem` is at the position of the mushroom. |
| GRO-E7 | GRO-BML-002, GRO-BML-003 | Put `red_mushroom`, and `stone` 3 blocks above it. Power the dispenser 20 times. | The mushroom stays. The dispenser holds 44 bone meal. |
| GRO-E8 | GRO-BML-002 | Put `crimson_fungus` on `crimson_nylium`. Power the dispenser 20 times. | A `crimson_stem` is at the position of the fungus. |
| GRO-E9 | GRO-BML-002 | Put `crimson_fungus` on `warped_nylium`. Power the dispenser 20 times. | The fungus stays. The dispenser holds 64 bone meal. |
| GRO-E10 | GRO-BML-002, GRO-GRS-001 | Let the dispenser hit a grass block with air above it. Power it one time, then one more time. | After each use, the block above the grass block is not air. The dispenser holds 63 bone meal after each use. |
| GRO-E11 | GRO-BML-002 | Do the steps of GRO-E10 on a `moss_block`. | The same result as GRO-E10. |
| GRO-E12 | GRO-BML-002 | Do the steps of GRO-E10 on a 5 × 5 area of `crimson_nylium`. | The same result as GRO-E10. |
| GRO-E13 | GRO-SAP-003, GRO-BML-002 | Put a `mangrove_propagule` with `hanging` true and `age` 0 below `mangrove_leaves`. Power the dispenser 20 times. | The propagule has `age` 4. The dispenser holds 60 bone meal. |
| GRO-E14 | GRO-TRE-002, GRO-BML-002 | Put `azalea`. Power the dispenser 20 times. | An `oak_log` is at the position of the azalea. |
| GRO-E15 | GRO-TRE-001, GRO-TRE-002 | Put `poplar_sapling`. Power the dispenser 20 times. | A `poplar_log` is at the position of the sapling. |
| GRO-E16 | GRO-BML-002 | Put one `pale_oak_sapling`. Power the dispenser 20 times. | The sapling stays. The dispenser holds 64 bone meal. |
| GRO-E17 | GRO-SAP-001, GRO-SAP-003 | Put `oak_sapling` with `stage` 0 in daylight. Put `oak_sapling` with `stage` 0 in a closed box of `stone`. Put a `mangrove_propagule` with `hanging` false on `mud`, in a second closed box. Set `random_tick_speed` to 4096 for 9 seconds. | An `oak_log` is at the position of the first sapling. The second sapling stays with `stage` 0. A mangrove tree with `mangrove_log` is at the position of the propagule. |

## Unresolved

- **U1.** GRO-PLC-001. The sets that a feature placement makes in a live dimension. Their flag
  words decide the neighbor updates, the shape updates and the client sync around a feature, for
  example an observer next to a tree that grows. They also decide the bees of a beehive that a tree
  decorator places. No specification of the feature types states these sets.
