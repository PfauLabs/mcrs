# Flat generator: behavioural specification

Version: see `assets/minecraft/version.json`.

This document states the flat generator and its settings. It states the blocks and the biomes of
a column that it makes, and the structures and the features that it places. `dimension-generator.md` states how
a dimension gets the generator type `minecraft:flat`. These are outside this document:

- the spawn position of a flat dimension;
- the presets of the flat world screen of the client;
- the server property for the flat settings.

## 0. Conventions

### 0.1 Terms

- **Flat dimension**: a dimension with the generator type `minecraft:flat` (DIM-GEN-001).
- **Flat settings**: the object in the field `settings` of the generator of a flat dimension.
- **Layer**: an object of the list `layers` of the flat settings.
- **Layer column**: the list of blocks that the layers give, from the first layer to the last
  layer. A layer with the height `h` adds its block `h` times.
- **Flat biome**: the biome that FLAT-SET-003 gives.
- **Void settings**: flat settings in which each layer has the block `minecraft:air`. A list
  `layers` with no layer is also void settings.
- **Low layer block**: a block that is not "blocks motion, or has a fluid" in the table of
  `heightmap.md`. `minecraft:torch` and `minecraft:air` are low layer blocks.
  `minecraft:glass` and `minecraft:water` are not.
- **Decoration step**: an index of the list `features` of a biome file. The names of the steps
  are those of `generation-stages.md`, GEN-STG-009. The step `lakes` has the index 1. The steps
  `underground_structures` and `surface_structures` have the indices 3 and 4.
- **`min_y`** and **`height`**: the fields of the dimension type of the flat dimension.

### 0.2 Provenance and kind

The labels of `registry.md`, section 0.3, apply. The kinds of rule are those of `README.md`,
section "Semantics, not accidents".

### 0.3 ID prefixes

| Prefix | Subject |
|--------|---------|
| `FLAT-SET` | the fields of the flat settings, their default values and their errors |
| `FLAT-COL` | the blocks and the biomes of a column |
| `FLAT-STR` | the structures of a flat dimension |
| `FLAT-FEA` | the features of a flat dimension |

---

## 1. Settings

### FLAT-SET-001: Fields

- **Observer:** a data pack.
- **Behavior:** the flat settings are a JSON object with these fields:

| Field | Value | Required | Value when absent |
|-------|-------|----------|-------------------|
| `layers` | a list of layers, with zero or more entries | yes | none |
| `biome` | a biome key | no | FLAT-SET-003 |
| `features` | a boolean | no | `false` |
| `lakes` | a boolean | no | `false` |
| `structure_overrides` | a structure set key, a list of structure set keys, or a tag of structure sets with `#` | no | FLAT-STR-001 |

- **Layer:** a layer is a JSON object with these fields. Both fields are required.

| Field | Value |
|-------|-------|
| `block` | a key of the registry `minecraft:block`, with no block state properties. The layer uses the default state of the block. |
| `height` | an integer from 0 to 4064 |

- **Sum:** the sum of the heights of the layers is 4064 or less.

Provenance: `source_suggested_black_box_confirmed` by FLAT-E1, FLAT-E2 and FLAT-E4. The dimension
files of the folder `valid/` use each form of the table, and the server loads them. Kind:
semantic. Confidence: high.

### FLAT-SET-002: Errors

- **Observer:** a data pack.
- **Behavior:** the flat settings fail to decode in each of these cases. The dimension file then
  fails as DIM-GEN-001 states.
  - The field `settings` or the field `layers` is absent.
  - A `height` is less than 0 or more than 4064.
  - The sum of the heights is more than 4064. A sum of exactly 4064 is valid.
  - A `block` is not a key of `minecraft:block`. A key with block state properties, for example
    `minecraft:oak_log[axis=x]`, is not a key.

Provenance: `source_suggested_black_box_confirmed` by FLAT-E4. Kind: semantic. Confidence: high.

### FLAT-SET-003: The flat biome

- **Observer:** a player in normal play, and a data pack.
- **Behavior:** the flat biome is the biome of the field `biome`. When the field is absent, or
  when its value is not a key of the registry `minecraft:worldgen/biome`, the flat biome is
  `minecraft:plains`. The load of the dimension file does not fail.

Provenance: `source_suggested_black_box_confirmed` by FLAT-E1. Kind: semantic. Confidence: high.

### FLAT-SET-004: The settings of the world preset

- **Observer:** a player in normal play.
- **Behavior:** the world preset `minecraft:flat` of the vanilla data pack gives the overworld the
  flat generator with these flat settings:

| Field | Value |
|-------|-------|
| `layers` | `minecraft:bedrock` with the height 1, `minecraft:dirt` with the height 2, `minecraft:grass_block` with the height 1 |
| `biome` | `minecraft:plains` |
| `features` | `false` |
| `lakes` | `false` |
| `structure_overrides` | `minecraft:strongholds` and `minecraft:villages` |

- **Source:** these values are data. A data pack that replaces the world preset changes them. The
  generator has no default layers of its own: a flat generator with no `settings` is an error
  (FLAT-SET-002).

Provenance: `black_box_confirmed` by the file `data/minecraft/worldgen/world_preset/flat.json` of
the client jar, and by FLAT-E1 and FLAT-E2. Kind: semantic. Confidence: high.

## 2. The column

### FLAT-COL-001: Blocks

- **Observer:** a player in normal play, and a save file.
- **Behavior:** let `n` be the number of blocks of the layer column. The block with the index `i`
  of the layer column goes to the height `min_y + i` in each block column of the dimension. A
  layer with the height 0 adds no block.
- **Cut:** when `n` is more than `height`, the layer column stops at the height
  `min_y + height − 1`. The blocks after that index go nowhere. This is not an error.
- **Above:** each block above the layer column is `minecraft:air`.
- **Low layer block:** FLAT-COL-003 states when a block of a low layer block goes into the column.
- **No carvers:** the flat generator runs no carver of the flat biome.

Provenance: `source_suggested_black_box_confirmed` by FLAT-E1, and by FLAT-E8 for the carvers.
Kind: semantic. Confidence: high.

### FLAT-COL-002: Biomes

- **Observer:** a player in normal play, the vanilla client and a save file.
- **Behavior:** each cell of the biome container of each section of a flat dimension holds the
  flat biome (`section-biomes.md`, BIO-SEC-001). This is also true above the layer column and
  for void settings.

Provenance: `source_suggested_black_box_confirmed` by FLAT-E1. Kind: semantic. Confidence: high.

### FLAT-COL-003: A layer of a low layer block

- **Observer:** a player in normal play.
- **Behavior:** a low layer block of the layer column goes into the column in the decoration step
  `top_layer_modification`. It goes after the features of the flat biome in that step. Thus it goes after
  the structures and the other features of the column. It goes only into the cells of its height
  that are still `minecraft:air` then. A structure block or a feature block at that height stays.
- **Structures:** a structure that finds the surface of a column does not see a layer of a low
  layer block (FLAT-STR-003).

Provenance: `source_suggested_black_box_confirmed` by FLAT-E3, FLAT-E6 and FLAT-E8. FLAT-E3
compares a top layer of `minecraft:torch` with a top layer of `minecraft:glass`. In FLAT-E6, plants
grow at the height of the torch layer at about the density of a world with no torch layer. In
FLAT-E8, a feature of the step `top_layer_modification` places blocks into the cells of the torch
layer. Kind: semantic. Confidence: high. FLAT-DEV-001 records the difference from the reference.

### FLAT-COL-004: The sea level

- **Observer:** the vanilla client, and a player in rain.
- **Behavior:** the sea level of a flat dimension is -63. The layers and the dimension type do
  not change it. The packets `login` and `respawn` send it (`dimension-change.md`, DIM-CHG-004).

Provenance: `source_suggested_black_box_confirmed` by DIM-CHG-E1 of `dimension-change.md`.
Kind: semantic. Confidence: high.

## 3. Structures

### FLAT-STR-001: The structure sets of a flat dimension

- **Observer:** a player in normal play, and a data pack.
- **Behavior:** a flat dimension places the structures of these structure sets:
  1. Take the structure sets of `structure_overrides`. When the field is absent, take each entry
     of the registry `minecraft:worldgen/structure_set`.
  2. Keep a structure set only when one of its structures has the flat biome in its field
     `biomes`.
- **Value that does not decode:** a value of `structure_overrides` that does not decode, for
  example a key that is not an entry, has the effect of an absent field. The load of the
  dimension file does not fail.
- **Empty list:** an empty list gives no structure set.
- **World option:** when the world option `generate_structures` is `false`, no structure set of this
  list makes a structure (`generation-stages.md`, GEN-STG-011).

Provenance: `source_suggested_black_box_confirmed` by FLAT-E2, and by GEN-E6 of
`generation-stages.md` for the world option. Kind: semantic. Confidence: high.

### FLAT-STR-002: The seed of concentric rings

- **Observer:** a player in normal play.
- **Behavior:** in a flat dimension, the placement type `minecraft:concentric_rings` uses the
  seed 0 in place of the world seed. The ring positions use this seed.
  Thus the strongholds of a flat dimension are at the same positions for each world seed. The
  other placement types use the world seed.

Provenance: `source_suggested_black_box_confirmed` by FLAT-E2 and FLAT-E5. The nearest stronghold
is at the same position for the seeds 42 and 7. The nearest plains village is not. Kind:
semantic. Confidence: high.

### FLAT-STR-003: The surface that a structure sees

- **Observer:** a player in normal play.
- **Behavior:** a structure can ask the surface of a column of a flat dimension. The surface is
  above the top block of the layer column that is not a low layer block. A low layer block above
  that block does not change the surface.

Provenance: `source_suggested_black_box_confirmed` by FLAT-E3. With a top layer of
`minecraft:torch`, a village sets its paths in the grass layer below the torch layer. With a top
layer of `minecraft:glass`, the village sets its paths in the glass layer. Kind: semantic.
Confidence: medium. FLAT-DEV-001 records the difference from the reference.

## 4. Features

### FLAT-FEA-001: The features of the flat biome

- **Observer:** a player in normal play.
- **Behavior:** a flat dimension places the features of the decoration steps of the flat biome
  only when all of these conditions are true:
  - `features` is `true`;
  - the flat settings are not void settings, or the flat biome is `minecraft:the_void`.
- **Steps:** when it places them, it places each decoration step of the flat biome except
  `underground_structures` and `surface_structures`. The structures of those steps still place
  (FLAT-STR-001).
- **Lakes:** when `lakes` is `true`, FLAT-FEA-002 replaces the step `lakes`.
- **Otherwise:** the flat dimension places no feature of the flat biome. FLAT-FEA-002 and
  FLAT-COL-003 still apply.

Provenance: `source_suggested_black_box_confirmed` by FLAT-E3, FLAT-E7 and FLAT-E8. FLAT-E3 shows
the absence of the step `underground_structures` by its fossils. FLAT-E7 shows that `layers` with
no layer is void settings. FLAT-E8 shows the absence of the steps `underground_structures` and
`surface_structures` with marker features. Kind: semantic. Confidence: high.

### FLAT-FEA-002: Lakes

- **Observer:** a player in normal play.
- **Behavior:** when `lakes` is `true`, the step `lakes` of a flat dimension holds these two
  placed features, in this order: `minecraft:lake_lava_underground` and
  `minecraft:lake_lava_surface`. This is also true when `features` is `false`. When `features` is
  also `true`, these two features replace the features of the step `lakes` of the flat biome.

Provenance: `source_suggested_black_box_confirmed` by FLAT-E3 and FLAT-E7. FLAT-E7 shows the
replacement with a data pack biome that has a geode in its step `lakes`. The vanilla data cannot
show the order of the two features. Kind: semantic. Confidence: medium.

## Experiments

Each experiment runs the server jar that `tools/vanilla-server/run.sh fetch` gets. The server
gets console commands on its standard input. Each world is new at the first start, and no player
joins. A pack folder of `fixtures/flat-generator/` goes into the folder `world/datapacks/` before
the first start. The server enables it. The pack `extra/` adds the biomes and the dimensions of FLAT-E7 and FLAT-E8. The fixtures are in `docs/spec/fixtures/flat-generator/`.

| Experiment | Rules | Steps | Result |
|------------|-------|-------|--------|
| FLAT-E1 | FLAT-SET-001, FLAT-SET-003, FLAT-SET-004, FLAT-COL-001, FLAT-COL-002 | Run A: set `level-seed=42` and `level-type=minecraft:flat`, and use the pack `valid/`. Force-load chunks in each dimension of the pack. Test blocks and biomes with `execute if block` and `execute if biome`. | The blocks of each column follow the layer column from `min_y`. A layer with the height 0 adds no block. In a dimension with the height 16, 40 layers of stone end at the height 15. The biome is the flat biome at each height. A missing biome and an unknown biome give `minecraft:plains`, and the log has an error line for each. The overworld has the layers of the world preset. The fixture is `e1-layers.txt`. |
| FLAT-E2 | FLAT-SET-001, FLAT-SET-004, FLAT-STR-001, FLAT-STR-002 | Run A. Use `locate structure` in the overworld and in the dimensions of the pack. | With no `structure_overrides`, the game finds a plains village, a mineshaft and a stronghold, but no desert pyramid and no desert village. An empty list gives no structure. An unknown key gives the result of no field. A tag gives only its sets. The world preset finds a village and a stronghold but no mineshaft. The fixture is `e2-structures.txt`. |
| FLAT-E3 | FLAT-COL-003, FLAT-STR-003, FLAT-FEA-001, FLAT-FEA-002 | Run A. Count blocks with `fill` and the mode `replace`. Then stop the server with `save-all flush` and `stop`. Count blocks in the region files with a script outside the repository. | With `features` set to `true` in plains, the game places trees and grass, and with `false` it places none. With void settings in plains, it places no block. With void settings in `minecraft:the_void`, it places the platform of stone only when `features` is `true`. In a desert with 250 layers of sandstone, it places geodes, lava lakes and cacti, but no fossil. A noise dimension with the same biome holds the bone blocks of fossils. With `lakes` only, it places lava and no geode. Below a village, a torch layer keeps the village blocks, and the paths are one block lower than with a glass layer. The fixture is `e3-features.txt`. |
| FLAT-E4 | DIM-GEN-001, FLAT-SET-002 | Run C: set `level-type=minecraft:normal`, and use the pack `invalid/`. | The load fails, and the server stops. The log has one error for each file of the pack, except `sum_max.json`. The fixture is `e4-load-errors.txt`. |
| FLAT-E5 | DIM-GEN-002, FLAT-STR-002 | Run D: set `level-seed=7` and `level-type=minecraft:normal`, and use the pack `override/`. Test the overworld, and use `locate structure`. Stop the server. Remove the pack folder, and start the server again. Test a new column. | The overworld has the layers of the pack file. The nearest stronghold is at the same position as in run A, and the nearest plains village is at another position. After the second start, a new column has noise terrain. The fixture is `e5-selection.txt`. |
| FLAT-E6 | FLAT-COL-003 | Run E: set `level-seed=42` and `level-type=minecraft:normal`, and use the pack `valid/`. Force-load the box of FLAT-E3 in `fgen:feattorch` and in `fgen:feat`. Then force-load a second box in `fgen:feattorch`, 2000 blocks away. Count plants and torches with `fill`. | In each box, short grass grows at the height of the torch layer at about the density of the surface of `fgen:feat`. Most of the other cells hold torches. The fixture is `e6-low-layer.txt`. |
| FLAT-E7 | FLAT-FEA-001, FLAT-FEA-002 | Run G: set `level-seed=42` and `level-type=minecraft:normal`, and use the pack `extra/`. Its biome `fgen:geode_lakes` has a geode in the step `lakes`. Force-load chunks, and count blocks with `fill` and in the region files. | With `features` only, the game places geodes. With `features` and `lakes`, it places lava lakes and no geode. Void settings with no layer and `features` set to `true` give no block. The fixture is `e7-steps.txt`. |
| FLAT-E8 | FLAT-COL-001, FLAT-COL-003, FLAT-FEA-001 | Run H: set `level-seed=42` and `level-type=minecraft:normal`, and use the pack `extra/`. Its biome `fgen:markers` has a marker feature in each of the steps `underground_structures`, `surface_structures` and `vegetal_decoration`. In the step `top_layer_modification`, it has a marker feature after `minecraft:freeze_top_layer` that places a block only into air at the height of a torch layer. Force-load a box in `fgen:markers`, then a second box 2000 blocks away. Count the marker blocks with `fill`. Force-load chunks in `fgen:nocarve`, and count its blocks in the region files. | In each box, the game places the markers of `vegetal_decoration` and no marker of the two structure steps. The marker of `top_layer_modification` is in some cells of the torch layer, and torches are in most of the other cells. `fgen:nocarve` has 250 layers of stone in plains with no structure set. Its stone holds no cave air, air, lava or water, so no carver runs. The fixture is `e8-markers.txt`. |

## Unresolved

None.

## Intentional deviations

### FLAT-DEV-001: The class of a low layer block is fixed at the load

- **Rule:** FLAT-COL-003 and FLAT-STR-003.
- **Reference:** the dedicated server removes the low layer blocks from the layer column the
  first time that it places a feature in the dimension. Before that time, the terrain of a column
  holds the low layer blocks, and a structure counts such a layer as solid. Thus the first
  columns of a new world can differ from the later columns. The client does this removal when it
  opens or creates a world, before the first column.
- **Reason:** the content of a column must not depend on the order of generation
  (`generation-stages.md`, GEN-STG-009). mcrs uses the class of each layer from the load.
- **Visible to the client:** yes, in the first columns of a new world with a layer of a low layer
  block. There a structure can be one block higher than in the game.
- **Bug reference:** `none`.
- **Test:** a differential test compares columns that the game generated after its first
  feature step.

## Known vanilla quirks

None.
