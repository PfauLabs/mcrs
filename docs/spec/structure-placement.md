# Structure placement: the generators of the draws

Version: see `assets/minecraft/version.json`.

This document states which generator gives each random draw of a structure while a chunk places it.
It does not state the choice of the pieces, the layout of a structure or the blocks of a piece.
`docs/structures.md` states the order of the structures, of the starts and of the pieces.

## 0. Conventions

### 0.1 Terms

- **Structure in a chunk**: the placement of all starts of one structure that reach one chunk. It is
  one step of world generation.
- **Placement stream**: the generator that one structure in a chunk has for all its starts and
  pieces. `docs/structures.md`, M5, states its seed.
- **Level generator**: a second generator that the game has for a chunk, besides the placement
  streams.
- **Setup of a mob**: the random values that a mob gets when a structure makes it. Examples: its
  main hand, its equipment, its variant, and that it is a baby. The UUID of the mob is not a part of
  its setup.
- **Draw**: one value of 32 bits or one value of 64 bits of a generator, as `loot.md`, LOOT-RND-006,
  states it.

### 0.2 Provenance and confidence

The labels of `registry.md`, section 0.3, apply. The kinds of rule are those of `README.md`, section
"Semantics, not accidents". A path without a folder is in `docs/spec/`. The sources of evidence are:

- `tools/vanilla-server/experiments/structure-level-random/record.jsonl`, in short `record.jsonl`:
  structures that new worlds of the game generated. `run.py` beside it is the procedure.
- `tools/vanilla-server/experiments/template-loot-draws/draws.jsonl`, in short `draws.jsonl`: the
  seeds of the containers after the data markers. `container-loot.md`, section 0.3, describes it.
- `crates/rules/worldgen/mcrs_minecraft_worldgen_generator/tests/fixtures/structure_geometry.bin`,
  in short the geometry fixture: the state of the placement stream after each structure in a chunk.
  The code of the game made it, but a program of this repository gave it the two generators. Thus it
  shows which generator a draw uses. It does not show that a world has two generators.

### 0.3 ID prefixes

| Prefix | Subject |
|--------|---------|
| `STP-RND` | the generator of each draw |
| `STP-DEV` | the intentional deviations of section 4 |

---

## 1. The two generators

### STP-RND-001: The placement stream and the other draws

- **Observer:** a player and a data pack. The placement stream gives the blocks of the later pieces
  and the loot of the later containers.
- **Behavior:** in world generation, each draw of a structure in a chunk advances the placement
  stream, except the draws of this table. A draw of this table does not advance the placement
  stream.

| Structure type | Draws that do not advance the placement stream | Evidence | Label |
|----------------|-----------------------------------------------|----------|-------|
| `minecraft:desert_pyramid` | 26 draws of the cellar: one for the variant of the stair wall, then one for each of the 25 blocks of the roof | `record.jsonl`, geometry fixture | `source_suggested_black_box_confirmed` |
| `minecraft:woodland_mansion` | the setup of the mob of a marker `Mage` or `Warrior`; the number and the setup of the allays of a marker `Group of Allays` | `draws.jsonl`, geometry fixture | `source_suggested_black_box_confirmed` |
| `minecraft:ocean_ruin` | the setup of the drowned of a marker `drowned`, and of its mount | `draws.jsonl`, geometry fixture | `source_suggested_black_box_confirmed` |
| `minecraft:ocean_monument` | the setup of each elder guardian | geometry fixture | `source_suggested` |
| `minecraft:swamp_hut` | the setup of the witch and of the cat | geometry fixture | `source_suggested` |

- The rule applies to each mob that a piece or a data marker makes, also when the table does not
  name it. A mob from the entity list of a template has no draw in the placement stream.
- **Draws that stay in the placement stream:** the seed of each loot container is a draw of the
  placement stream. This includes the seed of a `minecraft:chest_minecart` of a mineshaft. The
  height of a desert pyramid is also such a draw.
- **UUID:** the UUID of an entity takes no draw from the placement stream or from the level
  generator.
- **`place structure`:** the command has one generator for all draws. There, the draws of the table
  advance the generator that gives the later seeds (`container-loot.md`, CTL-GEN-005).

A swamp hut takes no draw of the placement stream after its mobs. In a monument, only the wet
sponges of a later room can show the difference. No experiment on a server covers these two rows.

Example: a data pack puts one desert pyramid in each chunk, so a chunk places 4 of them. Each
pyramid takes one draw for its height. The third pyramid has its 4 chests in the chunk. The seed of
its first chest comes after 3 draws, not after 55 draws.

Provenance: the column Label. Kind: semantic. Confidence: high.

### STP-RND-002: The draws of the table are repeatable

- **Observer:** a player and an operator. A chunk that the server generates again has the same roof
  of the cellar, the same sound variant of the cat and the same number of allays.
- **Behavior:** the result of each draw of the table of STP-RND-001 depends only on the world seed,
  the data packs and the position of the chunk. The same world seed and the same chunk give the same
  result. The order in which the server generates the chunks does not change it.

Provenance: `source_suggested_black_box_confirmed` (`record.jsonl`: two worlds with one seed). The
label is `design` for the values of mcrs, which STP-DEV-001 states. Kind: semantic. Confidence:
high.

### STP-RND-003: The level generator of the game

- **Observer:** a player who compares two servers with one world seed.
- **Behavior:** in the game, the draws of the table of STP-RND-001 come from the level generator.
  The level generator is one Xoroshiro128++ generator (`loot.md`, LOOT-RND-006) for a chunk in the
  step that places the structures. All structures and features of the chunk share it. Its seed comes
  from the world seed `w` and from the lowest block `x` and `z` of the chunk, in these steps. All
  operations are on 64-bit integers, modulo 2⁶⁴.
  1. Let `a` and `b` be the values of LOOT-RND-005, step 1. Make a generator with the state
     `(mix(a), mix(b))`. Its first two values are `r0` and `r1`.
  2. Take the MD5 hash of the text `minecraft:worldgen_region_random`, as LOOT-RND-005, step 2. It
     gives `p` and `q`. Make a generator with the state `(p XOR r0, q XOR r1)`. Its first two values
     are `n0` and `n1`.
  3. Let `k` be the low 32 bits of `x × 3129871`, with the sign extended to 64 bits. Let `h = k XOR
     (z × 116129781)`. Let `g = h × h × 42317861 + h × 11`. Let `s` be `g >> 16`, with an arithmetic
     shift.
  4. The level generator starts at the state `(s XOR n0, n1)`.
- **Cellar:** a pyramid takes its 26 draws in each chunk that places it, also when the cellar is not
  in that chunk. A chunk puts only its own blocks. Thus a roof that crosses two chunks has blocks of
  two level generators.
- **Order in the roof:** the first draw is the `Bool` of the stair wall. Then each of the 25 blocks
  takes one `F`, along the local `x` of the piece and then along the local `z`. The block is
  `minecraft:sandstone` when `F < 0.33`, else `minecraft:sand`.

The start state in this rule is a fact of the game. STP-DEV-001 states what mcrs does.

Provenance: `source_suggested_black_box_confirmed` (`record.jsonl`, field `expected`: the roofs of
34 pyramids in the four orientations, each in two chunks or more). Kind: semantic. Confidence: high.

---

## 2. Experiments

- `run.py` of section 0.2 generates one world with one desert pyramid in each chunk. A chunk places
  4 pyramids. The field `draws` shows how many draws of the placement stream come before the seed of
  each chest. When the cellar advances the stream, each earlier pyramid adds 26 draws.
- The same script generates a second world with one desert pyramid in each square of 3 chunks. It
  compares each roof with the start state of STP-RND-003, for the orientation of the pyramid in the
  save.
- The same script generates a third world two times with one seed. It compares the roofs of the
  cellars, the setup of the mobs and of their riders, and the UUIDs.
- The geometry fixture gives the counts of draws for each structure type. Its harness must give the
  level a generator that is not the placement stream.

---

## 3. Unresolved

- A run on a server for the rows `minecraft:ocean_monument` and `minecraft:swamp_hut` of
  STP-RND-001. Procedure for the monument: find a chunk with an elder guardian and a later room with
  wet sponges. Compare its sponges with the two possible states of the placement stream.

---

## 4. Intentional deviations

**STP-DEV-001.**

- **Rule**: STP-RND-001, STP-RND-002 and STP-RND-003.
- **Reference**: all draws of the table of STP-RND-001 come from the level generator of STP-RND-003.
  In mcrs they come from a generator with another start state. STP-RND-001 and STP-RND-002 apply to
  it.
- **Reason**: no later draw of world generation depends on these values. A separate generator lets a
  piece take its draws without a state that all structures of the chunk share.
- **Visible to the client**: yes. With the same world seed, the roof of a cellar, the sound variant
  of a cat, the equipment of a drowned and the number of allays can be different from the game. The
  distributions are the same.
- **Bug reference**: none.
- **Test**: a differential test compares the placement stream after each structure in a chunk. For the
  setup of the mobs and the number of the allays, it gives mcrs the level generator of the geometry
  fixture and compares the values. In the roof and the stair wall of a cellar, it accepts
  `minecraft:sand` and `minecraft:sandstone` at each position that has a draw.
