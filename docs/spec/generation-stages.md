# Generation stages: neighbour needs and release of stage data

Version: see `assets/minecraft/version.json`.

This document states the statuses of world generation, the statuses that each step needs around
its column, and the columns that each step writes. It then states how long the stage data of a
column must stay, and what stays after a release. What each step computes is outside this
document. The save layout of a column is in `persistence.md`, SAVE-CHUNK-001. The noise biome
container is in `section-biomes.md`, BIO-SEC-001.

## 0. Conventions

### 0.1 Terms

- **Column**: the 16 × 16 block columns of one chunk, from the bottom to the top of the dimension.
- **Distance**: the distance between the columns `(x1, z1)` and `(x2, z2)` is
  `max(|x1 − x2|, |z1 − z2|)`. "Within `r` of a column" means at a distance of `r` or less. A
  column is within `0` of itself.
- **Status**: one of the ids of GEN-STG-001. "Status A is below status B" refers to the order of
  GEN-STG-001.
- **Step**: the generation work that takes a column from the status before a status `T` to the
  status `T`. "The step `T`" names the step by the status that it makes.
- **Reached status**: the last status whose step the world generator completed for a column. A
  column that the save holds as full has the reached status `minecraft:full`.
- **World generator**, **interest**: as `persistence.md`, section "Terms", defines them.
- **Saved column**: a column that the save holds at the status `minecraft:full`.
- **Target status**: the status that the world generator must make for a column (GEN-STG-004).
- **Demanded column**: a column that has a target status.
- **Stage data**: the data of a column that a step can read or write through a row of
  GEN-STG-002. "The stage data of `N` for `S`" is the data of `N` that a step reads when its row
  names the status `S`.
- **Release**: the world generator no longer holds stage data in a form that a step can read.
- **Content of a column**: the blocks, block entities, biomes, structures and heightmaps of a full
  column.

### 0.2 Provenance and confidence

The labels of `registry.md`, section 0.3, apply. The kinds of rule are those of `README.md`,
section "Semantics, not accidents".

### 0.3 ID prefixes

| Prefix | Subject |
|--------|---------|
| `GEN-STG` | statuses, neighbour needs, target statuses, release of stage data |
| `GEN-DEV` | intentional deviations of this document |

---

## 1. Statuses and steps

### GEN-STG-001: The statuses

- **Observer:** a save file and a player. The key `status` of a column record holds one of these
  ids (`persistence.md`, SAVE-CHUNK-001). A command that sets a block in a column below
  `minecraft:full` reports that the position is not loaded.
- **Behavior:** world generation has these statuses, in this order:

| Index | Status |
|-------|--------|
| 0 | `minecraft:empty` |
| 1 | `minecraft:structure_starts` |
| 2 | `minecraft:structure_references` |
| 3 | `minecraft:noise_biomes` |
| 4 | `minecraft:biomes` |
| 5 | `minecraft:terrain` |
| 6 | `minecraft:features` |
| 7 | `minecraft:initialize_light` |
| 8 | `minecraft:light` |
| 9 | `minecraft:spawn` |
| 10 | `minecraft:full` |

- A column gets the statuses in this order. The step `T` starts only when the reached status of
  the column is the status before `T`.
- Thus a column at `minecraft:empty` has completed no step.
- The world generator delivers a column to the world only at `minecraft:full`.

Provenance: `source_suggested_black_box_confirmed`. The registry `minecraft:chunk_status` of
`assets/mcrs/reports/registries.json` gives these ids the protocol ids 0 to 10 in this order. GEN-E2
and GEN-E4 (section "Experiments") show that the game continues a column from its reached status.
GEN-E4 shows that a column below `minecraft:full` is not in the world. Kind: semantic. Confidence:
medium.

### GEN-STG-002: What each step needs from the columns around it

- **Observer:** a player and a save file. A result that crosses a column border is the same on
  both sides of the border. For example, a tree whose leaves cross a border is whole in both
  columns.
- **Behavior:** a step `T` of a column `C` has the rows of this table. Before the step starts,
  each column within `r` of `C` has the status `S` or a later status. The step reads the stage
  data of those columns for `S`.

| Step `T` | Status `S` | Radius `r` |
|----------|------------|------------|
| `minecraft:structure_starts` | none | none |
| `minecraft:structure_references` | `minecraft:structure_starts` | 8 |
| `minecraft:noise_biomes` | none | none |
| `minecraft:biomes` | `minecraft:noise_biomes` | 1 |
| `minecraft:terrain` | `minecraft:structure_starts` | 8 |
| `minecraft:features` | `minecraft:terrain` | 1 |
| `minecraft:features` | `minecraft:structure_starts` | 8 |
| `minecraft:initialize_light` | none | none |
| `minecraft:light` | `minecraft:initialize_light` | 1 |
| `minecraft:spawn` | `minecraft:features` | 1 |
| `minecraft:full` | none | none |

- Each step also reads the stage data of `C` itself for the status before `T`.
- The rows with the status `minecraft:structure_starts` read the structure starts of the columns
  around `C`. A structure of a start can place blocks in `C`, and the step `minecraft:terrain` of
  `C` can change its terrain around that structure.
- The step `minecraft:noise_biomes` needs no column around it. GEN-DEV-003 records the difference
  from the game.
- GEN-STG-009 states which content of a neighbour a step reads.
- The noise biomes of a column stay until its own step `minecraft:features` (BIO-SEC-001). At that
  time, each column within 1 of it is at `minecraft:terrain` or later. Thus each of them completed
  its step `minecraft:biomes`.

Block writes:

- Only the step `minecraft:features` writes blocks into a column other than `C`. It can write into
  each column within 1 of `C`, and into no column farther away.
- Thus a column at `minecraft:terrain` can hold blocks from the step `minecraft:features` of a
  neighbour.
- A column at `minecraft:structure_starts` or `minecraft:noise_biomes` holds only air.
- The steps `minecraft:light`, `minecraft:spawn` and `minecraft:full` change no block.
- The step `minecraft:light` can change the light of each column within 1 of `C`, and of no column
  farther away.

Provenance: `source_suggested_black_box_confirmed` for the block writes and the light writes, and
for each row with these limits:

- GEN-E1 (section "Experiments") confirms the rows of the steps `minecraft:structure_references`,
  `minecraft:biomes` and `minecraft:light`, and the row of `minecraft:features` with the status
  `minecraft:terrain`. A change of one of these rows changes the ring of GEN-STG-003.
- GEN-E1 and GEN-E4 confirm the block writes and the light writes.
- GEN-E1 and GEN-E5 confirm that the steps `minecraft:terrain` and `minecraft:features` read the
  structure starts of other columns. In the save of GEN-E1, no column references a structure start
  farther than 6. A column at a distance of 5 from a start holds blocks of its structure. In
  GEN-E5, the step `minecraft:terrain` changes a column at a distance of 2 from a start.

`source_suggested` for the radius 8 of the rows of `minecraft:terrain` and `minecraft:features`
with the status `minecraft:structure_starts`. The ring of GEN-E1 is the same for each radius up to
9. The distances that GEN-E1 and GEN-E5 show are lower bounds. `source_suggested` for the row of
`minecraft:spawn`. The row of `minecraft:light` already makes each column within 1 reach
`minecraft:initialize_light` before the step `minecraft:spawn`. Thus no ring and no save can show
this row. Kind: semantic. Confidence: medium.

### GEN-STG-003: The ring around a full column

- **Observer:** a save file of the game. The game makes some columns full and generates the
  columns around them. Let `d` be the distance of a column record to the nearest full column. Then
  the record holds the status of this table for `d`, or a later status.
- **Behavior:** a column reaches `minecraft:full` only when each column at the distance `d` has
  the status of this table or a later status. A column farther than 11 needs no status.

| Distance `d` | Least status |
|--------------|--------------|
| 1 | `minecraft:initialize_light` |
| 2 | `minecraft:terrain` |
| 3 | `minecraft:noise_biomes` |
| 4 to 11 | `minecraft:structure_starts` |

- The table follows from GEN-STG-002 and GEN-STG-004. It has no data of its own. A conflict
  between this table and GEN-STG-002 is a defect of this table.

Provenance: `source_suggested_black_box_confirmed` by GEN-E1 (section "Experiments"). Kind:
semantic. Confidence: high.

### GEN-STG-004: Target statuses

- **Observer:** a user of the library. The world generator makes a column to its target status.
- **Behavior:** the target status of a column is the highest status that these items give it:
  1. The world generator answers a read of a column (`persistence.md`, SAVE-COLUMN-005). When the
     save has no saved column at that position, the column gets the target `minecraft:full`.
  2. A column `C` has the target `T`. Let `U` be a step up to `T`, with a row `(S, r)` in
     GEN-STG-002. Then each column within `r` of `C` gets the target `S`.
- A column with no target status is not a demanded column. The world generator does not start a
  column that is not demanded.
- A saved column has the reached status `minecraft:full`. Item 2 never makes the world generator
  run a step of a saved column.
- The target status of a column can go up when the interest grows. It can go down when the
  interest shrinks.

Provenance: `source_suggested_black_box_confirmed` by GEN-E1 (section "Experiments") for item 2.
In GEN-E1, each record holds the status that item 2 gives it from the full columns. `design` for
item 1, because it follows from the persistence rules of mcrs. Kind: semantic. Confidence: medium.

### GEN-STG-005: A full column beside a column that the world generator makes

- **Observer:** a player and a save file. A tree or an ore vein of a new column at the border of a
  full column can place blocks in the full column.
- **Behavior:** a column `N` at `minecraft:full` is within `r` of a column `C` that the world
  generator makes. `N` can be a saved column or a column that the world holds.
  - For each row of GEN-STG-002, the stage data of `N` is the current content of `N`.
  - The step `minecraft:features` of `C` writes blocks into `N` when `N` is within 1 of `C`.
  - A write into `N` changes the content of `N`. The world then holds `N` as a changed column.
- These items apply also when the world generator makes `C` again (GEN-STG-007 and GEN-STG-010).
- No step of `N` runs again. The step `minecraft:features` of `N` wrote blocks into the first copy
  of `C`. The copy that the world generator makes again does not get these blocks.
- The content of a column that the world generator makes again beside `N` can differ from its
  first content (`persistence.md`, SAVE-COLUMN-005).
- This document releases no data of a column at `minecraft:full`. `persistence.md` states when such
  a column leaves memory.

Results:

- When the world generator makes a column again, a column at `minecraft:full` within 1 of it can
  get new blocks.
- The writes of `C` into `N` depend on the current blocks of `N`. For example, an ore vein of `C`
  does not replace a block of `minecraft:diamond_block` in `N`.

Provenance: `source_suggested_black_box_confirmed` by GEN-E3 (section "Experiments"). GEN-E3 shows
the writes into a full column from a column made again. It also shows that the column made again
reads the current content of the full column. Kind: semantic. Confidence: medium.

### GEN-STG-009: The content that a step reads

- **Observer:** a player and a save file. The content of each full column depends only on the
  seed, the data pack and the position of the column. The order of the steps of two columns does
  not change it. The exception is a column whose step `minecraft:features` runs within 1 of a
  column at `minecraft:full` (GEN-STG-005).
- **Behavior:** a step reads the stage data of a neighbour `N` for the status `S` of its row. That
  stage data is the content of `N` when `N` reached `S`. It holds no result of a later step.
- The step `minecraft:features` runs in four phases. A decoration step of the biome field
  `features`, and a structure by its field `step`, belong to one phase:

| Phase | Decoration steps |
|-------|------------------|
| 1 | `raw_generation`, `lakes`, `local_modifications`, `underground_structures`, `surface_structures`, `strongholds` |
| 2 | `underground_ores`, `underground_decoration`, `fluid_springs` |
| 3 | `vegetal_decoration` |
| 4 | `top_layer_modification` |

- **Base content:** the base content of a column for phase 1 is its content at
  `minecraft:terrain`. For each later phase, it is the content after the merge of the phase before.
- **Read:** a phase of a column `C` reads a block at the position `p` as follows:
  1. When the same phase of `C` wrote `p` before, the read gives the last such write.
  2. Otherwise, the read gives the block of the base content of the column that holds `p`.
- **Heightmaps:** a phase of `C` reads the heightmaps of `C` and of each column within 1 of `C`.
  They agree with the block reads of the phase. Thus they start from the base content of their
  column, and each write of the phase of `C` changes them, also in another column. The writes of
  the same phase of another column do not change them.
- **Rank:** the rank of the column `(x, z)` is `(x mod 3) · 3 + (z mod 3)`. Both remainders are
  Euclidean, from 0 to 2.
- **Merge:** the merge of a phase for a column `N` starts from the base content of `N`. Then it
  applies the writes of that phase from each column within 1 of `N`, `N` included. The writes of
  a column with a lower rank apply first. The writes of one column apply in the order that it
  made them. When two writes reach one position, the last write stays.
- The stage data of a column for `minecraft:features` is its content after the merge of phase 4.

Results:

- Two runs generate the same area in two orders, for example along two paths of a player. No
  column is made again. Each full column has the same content in both runs.
- A tree of `C` puts a log and leaves above the grass of a neighbour column. Then the decorator
  `minecraft:place_on_ground` of the tree reads the height of that block column. The height is that
  of the leaves, and the decorator places no `minecraft:leaf_litter` on the grass.

Provenance: `design`. `source_suggested` for the effect of a write of `C` on the heightmap of a
neighbour, consistent with GEN-E8 (section "Experiments"). Kind: semantic. Confidence: medium, and
high for that effect. GEN-DEV-004 records the difference from the game.

### GEN-STG-011: A world without structures

- **Observer:** a player in normal play, and a save file. The world option is the key
  `generate_structures` of `world_gen_settings.dat` (`persistence.md`).
- **Behavior:** the option is one value for all dimensions and all generator types. When it is
  `false`, each column that the world generator makes follows these items:
  1. **Starts:** the step `minecraft:structure_starts` makes no structure start. No structure set
     is exempt. This includes `minecraft:strongholds`, and each structure set that a flat
     dimension selects (`flat-generator.md`, FLAT-STR-001).
  2. **References and terrain:** with no start within 8 of the column, the column gets no structure
     reference. No structure changes its terrain. GEN-STG-012 states the effect of a saved start.
  3. **Structure blocks:** the step `minecraft:features` places no block of a structure.
  4. **Features:** the step `minecraft:features` places the same features of the biomes as with the
     value `true`. This includes a feature that places a structure template, for example
     `minecraft:fossil_coal`.
  5. **Random numbers:** each feature gets the same random numbers as with the value `true`. Its
     result can differ only where it reads a block or a height that a structure changed.
- The column gets the same statuses, and the rows of GEN-STG-002 stay the same.
- **Time of the choice:** a new world gets the value one time, at its creation, and the save keeps
  it. For a world with a save, the value of the save applies, and the server configuration does
  not change it. The server reads the value at its start. No command changes it.

Provenance: `source_suggested_black_box_confirmed` by GEN-E5 and GEN-E6 (section "Experiments").
GEN-E7 confirms that the value of the save applies. Kind: semantic. Confidence: high.

### GEN-STG-012: Saved structures in a world without structures

- **Observer:** a player and a save file. A user changes `generate_structures` from `true` to
  `false` in the save while the server does not run.
- **Behavior:** a saved column keeps its blocks, its structure starts and its structure references.
  A new column `C` within 8 of a saved start follows these items:
  1. The step `minecraft:structure_references` gives `C` a reference to the saved start in the same
     cases as with the value `true`.
  2. The step `minecraft:terrain` changes the terrain of `C` around the structure of the saved
     start, as with the value `true`.
  3. The step `minecraft:features` places no piece of that structure in `C`. Thus a village that
     crosses the border of the saved columns stops at that border.

Provenance: `source_suggested_black_box_confirmed` by GEN-E7 (section "Experiments"). Kind:
semantic. Confidence: high. GEN-DEV-006 records the difference of mcrs for items 1 and 2.

## 2. Release of stage data

### GEN-STG-006: When stage data can go

- **Observer:** a user of the library and a save file. The content of each full column that the
  world generator delivers is the same with and without a release.
- **Behavior:** let a row of GEN-STG-002 have the step `T`, the status `S` and the radius `r`. The
  row makes the stage data of a column `N` for `S` needed in each of these cases:
  1. A column within `r` of `N` has not completed its step `T`. This includes `N` itself and a
     column that is not demanded.
  2. The step `T` of a column within `r` of `N` runs now.
- The stage data of `N` for its reached status is also needed while `N` has not completed its
  next step. This applies at each reached status below `minecraft:full`.
- The world generator can release the stage data of `N` for `S` when nothing makes it needed. It
  must not release stage data that is needed.
- A release must not change the content of a column.
- For a column `N` at `minecraft:full`, GEN-STG-005 applies. The stage data of `N` is its current
  content, and the world generator does not release it.
- Example: the stage data of `N` for `minecraft:terrain` stays until each column within 1 of `N`
  completed `minecraft:features`. The stage data of `N` for `minecraft:noise_biomes` stays until
  each column within 1 of `N` completed `minecraft:biomes`.
- Example: a column at the edge of the demanded area keeps its stage data. A column outside the
  demanded area has not completed the step that needs it.

Results:

- A differential run generates the same area two times. One run makes each allowed release, and
  the other run makes no release. Each full column has the same content in both runs.
- No step reads stage data after its release.

Provenance: `design`. Kind: semantic. Confidence: medium. GEN-DEV-001 records the difference from
the game.

### GEN-STG-007: The reached status stays after a release

- **Observer:** a user of the library and a player.
- **Behavior:** a release keeps the reached status of the column.
  - While a column stays demanded, its reached status never goes down.
  - While a column stays demanded, the world generator does not make the column again. A release
    of its stage data does not change this.
  - The world generator delivers a full column one time while the column stays in interest
    (`persistence.md`, SAVE-COLUMN-005).
- A column that is not a saved column can lose its target status. Then the world generator can
  forget its reached status and its stage data. A later demand makes the column again from the
  seed (`persistence.md`, SAVE-COLUMN-005).

Results:

- A library user sees one delivery of each full column while the column stays in interest. This
  is also true when the world generator released the stage data of the columns around it.
- The blocks that the step `minecraft:features` of a neighbour wrote into a column stay in that
  column while it stays demanded. A column below `minecraft:full` gets each such block one time.
  GEN-STG-005 states the writes into a column at `minecraft:full`.

Provenance: `source_suggested_black_box_confirmed` by GEN-E2 (section "Experiments") for the
reached status. GEN-E2 shows that the game continues a column from its reached status, and does
not make the column again. In GEN-E2, the column went through a save and a restart (GEN-DEV-002).
`design` for the release. Kind: semantic. Confidence: medium.

### GEN-STG-008: Released stage data that a step needs again

- **Observer:** a user of the library and a player.
- **Behavior:** a step can need released stage data again. This occurs when a column `P` within
  `r` of `N` has not completed its step `T`, after the release. For example:
  1. `P` completed `minecraft:features`. Then `P` was no longer demanded, and the world generator
     forgot it (GEN-STG-007).
  2. `N` stayed demanded. Its stage data for `minecraft:terrain` was released.
  3. The interest grows, and `P` becomes demanded again.
  4. The step `minecraft:features` of `P` needs the stage data of `N` for `minecraft:terrain`. It
     also writes blocks into `N`.
- In this case, these results must be true:
  - The reached status of `N` does not change.
  - The content of `N` and the content of `P` are the same as with no release.
  - Let each column within 1 of `P` be below `minecraft:full`. Then the content of `P` is the same
    as its content from its first generation. The blocks from the first step
    `minecraft:features` of `P` are not placed two times in `N`.
- When a column within 1 of `P` is at `minecraft:full`, GEN-STG-005 applies to it.
- GEN-STG-010 states how the world generator gets the stage data of `N` back.

Provenance: `design`. Kind: semantic. Confidence: low. GEN-DEV-002 records the difference from the
game.

### GEN-STG-010: A step made again

- **Observer:** a user of the library and a player.
- **Behavior:** the world generator does not store released stage data. When a step needs it
  again, the world generator makes it again from the seed.
  - The stage data made again is equal to the released stage data. GEN-STG-009 makes each step a
    function of the seed, the data pack and the position.
  - Let each column within 1 of a column `P` be below `minecraft:full`. Then a step of `P` that the
    world generator makes again gives the same result as the first step of `P`. This includes the
    writes of each phase of `minecraft:features` into other columns.
- A repeated phase of `P` writes into another column `N` as follows:
  1. `N` is at `minecraft:full`. The writes apply to `N` (GEN-STG-005).
  2. `N` is below `minecraft:full`, and `N` has not completed the merge of that phase. The merge
     of `N` applies the writes (GEN-STG-009).
  3. `N` is below `minecraft:full`, and `N` completed the merge of that phase. The world generator
     drops the writes. The merge of `N` applied the writes of the first step of `P`.

Results:

- A column below `minecraft:full` gets each write of a neighbour one time, also when the
  neighbour is made again.
- A column at `minecraft:full` gets the writes of a neighbour that the world generator makes
  again.

Provenance: `design` for the stage data made again and for items 2 and 3. In normal play, the game
does not make a step again (GEN-DEV-002). GEN-DEV-002 records the result of the game for item 3.
Items 2 and 3 keep the result of normal play for a column below `minecraft:full`.
`source_suggested_black_box_confirmed` by GEN-E3 (section "Experiments") for item 1. Kind:
semantic. Confidence: medium.

---

## Experiments

Each experiment starts the server jar that `tools/vanilla-server/run.sh fetch` gets, with commands
on its standard input. The world has the seed `42`, except in GEN-E8. No player joins. Each run
stops the server with `save-all flush` and then `stop`. A script outside the repository reads the
region files. In GEN-E2, GEN-E3 and GEN-E8, it also edits them. The column `(496, 496)` is far from
the spawn of the world. GEN-E2, GEN-E3 and GEN-E4 each start from a new copy of the world of
GEN-E1. The forced column of GEN-E1 stays forced in that copy. Thus the game loads the full columns
of GEN-E1 at each start.

| Experiment | Rules | Steps | Result |
|------------|-------|-------|--------|
| GEN-E1 | GEN-STG-002, GEN-STG-003, GEN-STG-004 | Start with no world. Force-load the column `(496, 496)`. Wait 60 seconds, and stop the server. For each record below full, find the distance to the nearest full column. | The columns within 2 of `(496, 496)` are full. Each record at a distance from 1 to 11 holds the status of the table of GEN-STG-003 for its distance, and no later status. No record is farther than 11. The columns at `minecraft:terrain` hold leaves and grass. The columns at `minecraft:structure_starts` and `minecraft:noise_biomes` hold only air. A start of `minecraft:trial_chambers` is at a distance of 5 from full columns, and these columns hold its blocks. No column references a structure start farther than 6. |
| GEN-E2 | GEN-STG-001, GEN-STG-007 | Use a copy of the world of GEN-E1. In the record of the column `(492, 496)` at `minecraft:terrain`, change `minecraft:stone` in the palette of one section to `minecraft:diamond_block`. Start the server, and force-load the column `(492, 496)`. Stop the server, and read the record. | The record holds `minecraft:full`. The section holds the same number of `minecraft:diamond_block` blocks as after the edit, and no `minecraft:stone`. The log of the server has no error. |
| GEN-E3 | GEN-STG-005, GEN-STG-010, GEN-DEV-002 | Remove the records of the seven columns `(493, 493)` to `(493, 499)`. These columns are at `minecraft:initialize_light`. The columns `(494, 494)` to `(494, 498)` are full. Start the server, and wait 40 seconds. Stop the server. Compare each record with the world of GEN-E1. Then repeat the run from a new copy. Before the start, change `minecraft:stone` to `minecraft:diamond_block` in the section palettes of `(494, 497)` at the heights 0 to 31. | The game makes the seven columns again, to `minecraft:initialize_light`. Each column made again differs from its first content in many blocks, also between the two runs. Only columns within 1 of a column made again change. In the first run, the full column `(494, 497)` gets 7 blocks of `minecraft:coal_ore` at its border. These blocks continue an ore vein of `(493, 497)`. The columns `(494, 493)` and `(494, 499)` at `minecraft:initialize_light` and the columns at `minecraft:terrain` beside the seven columns also get new blocks. In the second run, the column `(493, 497)` holds the same ore vein. The full column `(494, 497)` gets no ore, and each `minecraft:diamond_block` stays. |
| GEN-E4 | GEN-STG-001, GEN-STG-002 | Force-load the column `(502, 496)` beside the full columns of GEN-E1. Wait 60 seconds, and stop the server. Verify that the column `(499, 496)` and each column within 1 of it are at `minecraft:initialize_light` or `minecraft:full`. Start the server. Set the block at `(7992, 319, 7944)` to air. Force-load the column `(499, 496)`, and wait 40 seconds. Set the same block to air again. Stop the server. Compare the blocks and the light of each record with the records before the second start. | The first command reports "That position is not loaded". The second command reports "Could not set the block". The five columns `(499, 494)` to `(499, 498)` go from `minecraft:initialize_light` to `minecraft:full`. No other record changes its status. No block of a record changes. The light changes in the five columns and in columns within 1 of them, and in no column farther away. |
| GEN-E5 | GEN-STG-002 | Start with no world, and set `generate-structures` to `false`. Repeat the steps of GEN-E1. Compare the blocks of each record at `minecraft:terrain` with GEN-E1. | The records form the same ring as in GEN-E1. The starts of `minecraft:village_plains` and `minecraft:trial_chambers` of GEN-E1 are in the column `(496, 490)`. Each record at `minecraft:terrain` at a distance of 2 from that column holds other blocks in GEN-E1. The record `(494, 492)` holds dirt in GEN-E1 and water in GEN-E5, at the heights 49 to 63. These changes are in each of its 16 rows of blocks along z, up to 15 blocks from the nearest column that completed `minecraft:features`. |
| GEN-E6 | GEN-STG-011 | Start two new worlds, one with `generate-structures` set to `true` and one with `false`. Use the pack `valid/` of `flat-generator.md`. In the overworld, force-load the columns `(496, 496)` and `(107, 48)`. Force-load the column `(9, 11)` of the flat dimension `fgen:allstruct`. Force-load 256 columns from `(0, 0)` in the Nether, and 1024 columns from `(0, 0)` in the noise dimension `fgen:noisedesert`. Wait until these columns are full, and stop the servers. Compare the records of the two worlds. | With `true`, `(107, 48)` holds a start of `minecraft:stronghold`. The Nether holds starts of `minecraft:fortress`, and `fgen:allstruct` holds starts of `minecraft:village_plains`. With `false`, no record of a dimension holds a start or a reference, and no block of these structures is there. In `fgen:noisedesert`, the bone blocks of the fossils are at the same positions in the two worlds, except one block of about 900. Diamond ore differs only within 1 of a column that references a structure in the world with `true`. |
| GEN-E7 | GEN-STG-011, GEN-STG-012 | Start a new world with `generate-structures` set to `true`. Force-load the column `(494, 488)`, wait 40 seconds, and stop the server. The column `(496, 490)` with the two starts of GEN-E5 is then full. Set `generate_structures` to 0 in `world_gen_settings.dat`, and keep the server property at `true`. Start the server, force-load the column `(497, 497)`, wait 40 seconds, and stop the server. Compare the new columns with the two worlds of GEN-E6. | The value in the save stays 0, and no new column holds a start. The new columns near `(496, 490)` hold references to its starts. The columns `(494, 493)` to `(498, 493)` at `minecraft:terrain` have the ground of the world with `true` at each position at the heights 32 to 95 where one of the two worlds has a fluid or air and the other has ground. No new column holds a block of the two structures. In the world with `true`, nine of these columns hold blocks of the trial chambers, and `(496, 493)` holds blocks of the village. |
| GEN-E8 | GEN-STG-009, `worldgen-feature.md` FEA-TRE-004 | Let `C` be the column `(7, -2)` of the seed `12345`. Get the records of the columns within 1 of `C` at `minecraft:terrain`. Get full columns with no feature around them from a pack whose biomes have an empty list `features`. Write these records into a new world without the pack. In the records of the eight neighbours of `C`, change the status to `minecraft:features`. Start the server, and force-load `C`. Stop the server, and read the columns within 1 of `C`. | Only `C` places features. A dark oak of `C` has its lowest logs at y 140. One of them is at `(117, 140, -32)`. The tree puts a log and leaves above `(117, 139, -33)`, and leaves above `(116, 139, -33)`. These two grass blocks are in the column `(7, -3)`. No `minecraft:leaf_litter` is on them. |

## Unresolved

None.

## Intentional deviations

### GEN-DEV-001: Stage data goes before the column goes

- **Rule:** GEN-STG-006.
- **Reference:** the game holds a column below full as one copy. It keeps that copy in memory
  while the column is in its load range, or while a generation in progress needs it. The game
  removes one part earlier: the noise biomes, at the step `minecraft:features` of the column
  (BIO-SEC-001). It removes no other stage data before the column leaves memory.
- **Reason:** stage data that no step can read again has no observer. mcrs releases it when the
  last step that needs it completes.
- **Visible to the client:** no. The content of each column is the same.
- **Bug reference:** `none`.
- **Test:** a differential test compares the content of each full column, not the time of a
  release.

### GEN-DEV-002: A column below full is not stored for a later read

- **Rule:** GEN-STG-007 and GEN-STG-008.
- **Reference:** when a column below full leaves memory, the game writes it to the save at its
  reached status. A later need reads it back at that status, and the game continues from there.
  The game never runs a step again for a status that a stored column reached. GEN-E3 shows the
  result of the game when the record of such a column is missing. The game makes the column again
  from the seed. Its step `minecraft:features` writes again into each column within 1, also into a
  column below full that got the first writes. GEN-STG-010, item 3, drops these writes.
- **Reason:** mcrs reads no column below full and writes none (`persistence.md`, SAVE-VERSION-001,
  SAVE-IO-010). The world generator makes such a column again from the seed.
- **Visible to the client:** no, when each column within 1 of the column made again is below full
  (GEN-STG-008). Yes, beside a column at full. There the column made again can differ from the
  column that the game continues from its record. The full column gets the writes of the column
  made again (GEN-STG-005).
- **Bug reference:** `none`.
- **Test:** a differential test of region files does not compare a column below full. It does not
  compare a column made again beside a full column, and it does not compare that full column.

### GEN-DEV-003: No column around a column at `minecraft:noise_biomes`

- **Rule:** GEN-STG-002.
- **Reference:** the step `minecraft:noise_biomes` needs each column within 8 at
  `minecraft:empty`. It reads there only the blending data of old terrain (`persistence.md`,
  SAVE-CHUNK-001, key `blending_data`).
- **Reason:** the world generator of mcrs does not blend new terrain with old terrain. Thus the
  step reads nothing around its column.
- **Visible to the client:** yes, only beside a saved column with `blending_data`. There the
  new terrain does not blend with the old terrain.
- **Bug reference:** `none`.
- **Test:** a differential test does not compare new columns within 8 of a saved column with
  `blending_data`.

### GEN-DEV-004: A step reads a fixed content of a neighbour

- **Rule:** GEN-STG-009.
- **Reference:** a step that reads a neighbour at the status `S` reads the latest content of that
  neighbour. That content can hold results of later steps of the neighbour and of other columns.
  Thus the order of the steps of two columns can change the result of a read.
- The placements of one placed feature in one column take their random numbers from one sequence. A
  read with another result can change how many numbers a tree takes. Then each later tree of that
  placed feature can have another position, type or shape. Thus the difference is not only at the
  border of the column.
- The order of the columns is not a function of the seed in the game. Two starts of the game with
  one seed can give different trees (`persistence.md`, E15).
- **Reason:** the content of a column must depend only on the seed, the data pack and the
  position. `persistence.md`, SAVE-COLUMN-005, and GEN-STG-010 depend on this for a column
  with no full column within 1.
- **Visible to the client:** yes. Trees, litter and other vegetation of a column can differ from
  those of the game. The game itself has no fixed result there. A height that such a block decides
  can also differ, for example the y of the first spawn (`persistence.md`, SAVE-NEW-004).
- **Bug reference:** `none`.
- **Test:** a differential test does not compare blocks that the step `minecraft:features` of two
  or more columns wrote. It also does not compare the vegetation of a column whose neighbours
  completed `minecraft:features`. To compare the placement of features, the test uses a column
  whose neighbours placed no feature, as in GEN-E8. A difference there is a defect.

### GEN-DEV-005: No write into a full column yet

- **Rule:** GEN-STG-005.
- **Reference:** the step `minecraft:features` of a column writes blocks into each column at
  `minecraft:full` within 1. GEN-E3 shows these writes.
- **Reason:** the world generator of mcrs does not implement the write into a full column of
  GEN-STG-005 yet. Issue #1270 tracks it. GEN-STG-005 states the expected behaviour.
- **Visible to the client:** yes, only beside a full column. A tree or an ore vein of a new column
  stops at the border of the full column.
- **Bug reference:** `none`.
- **Test:** a differential test does not compare the blocks that the step `minecraft:features` of
  another column writes into a full column.

### GEN-DEV-006: No reference to a saved structure start yet

- **Rule:** GEN-STG-012, items 1 and 2.
- **Reference:** a new column within 8 of a saved start gets a reference to that start, and the
  step `minecraft:terrain` changes the terrain of the column around the structure. GEN-E7 shows
  the references and the terrain.
- **Reason:** the world generator of mcrs does not read a saved structure start yet. Issue #81
  tracks the structure state of a loaded column. GEN-STG-012 states the expected behaviour.
- **Visible to the client:** yes, only in a world whose `generate_structures` changed from `true`
  to `false`. The terrain of a new column beside a saved structure does not follow the structure.
- **Bug reference:** `none`.
- **Test:** a differential test does not compare new columns within 8 of a saved start in a world
  whose `generate_structures` is `false`.
