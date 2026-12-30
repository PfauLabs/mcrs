# Jigsaw assembly: free space and corner constraint

Version: see `assets/minecraft/version.json`.

This document states how the free space of a jigsaw structure changes while pieces attach, and how
a corner constraint of a pool element accepts or rejects a piece. It does not state the choice of
pools, elements, rotations and jigsaw blocks, the ground heights of pieces, or the junctions. The
structure files and the pool files are data. The save layout of the pieces is in `persistence.md`,
SAVE-COLUMN-003.

## 0. Conventions

### 0.1 Terms

- **Box**: a bounding box of a piece, with the integer limits `minX`, `minY`, `minZ`, `maxX`,
  `maxY` and `maxZ`. The limits are inclusive.
- **Region of a box**: the real-valued cuboid from `(minX, minY, minZ)` to `(maxX + 1, maxY + 1,
  maxZ + 1)`.
- **Free space**: a set of points in the world. Its region is a union of cuboids.
- **Parent piece**: a piece that already belongs to the structure, and that offers a jigsaw block.
- **Candidate**: a piece that the assembly tries to attach to a jigsaw block of a parent piece. The
  assembly has already chosen the element, the rotation and the jigsaw block of the candidate.
  The candidate has a box in the world.
- **Outer free space**: the free space that the structure shares. A piece that is not inside the
  box of its parent uses it.
- **Inner free space**: the free space of one parent piece. It starts as the region of the box of
  that parent piece.
- **Corner constraint**: the optional field `corner_constraint` of a pool element.
- **Padding of the dimension**: the values `bottom` and `top` of the field `dimension_padding` of
  the structure.
- **Maximum distance**: the values `horizontal` and `vertical` of the field
  `max_distance_from_center` of the structure.
- **Fixed type**: a structure type that names its templates itself, not through a template pool.
  Examples: `minecraft:ruined_portal`, `minecraft:igloo` and `minecraft:shipwreck`.

### 0.2 Provenance and confidence

The labels of `registry.md`, section 0.3, apply. The kinds of rule are those of `README.md`,
section "Semantics, not accidents".

### 0.3 ID prefixes

| Prefix | Subject |
|--------|---------|
| `JIG-FREE` | the free space of an assembly |
| `JIG-CNR` | the corner constraint of a pool element |
| `JIG-GEN` | the jigsaw block that generates a structure, and a jigsaw block in a generated structure |

---

## 1. Free space

### JIG-FREE-001: The first outer free space

- **Observer:** a player and a data pack. The first outer free space decides which pieces fit.
- **Behavior:** the start piece has the box `B`, after the start piece moved to its ground height. Let `cx` and `cz` be the integer centre of `B`:
  `(minX + maxX) / 2` and `(minZ + maxZ) / 2`, with division that rounds toward zero. Let `cy` be
  the y of the start of the structure. Let `H` and `V` be the maximum distance, and let `lo` and
  `hi` be the lowest and the highest block y of the dimension. Then the outer free space is the
  cuboid from
  `(cx − H, max(cy − V, lo + bottom), cz − H)` to
  `(cx + H + 1, min(cy + V + 1, hi + 1 − top), cz + H + 1)`,
  minus the region of `B`.
- The assembly adds no piece when the maximum depth of the structure is 0.
- The start piece uses the outer free space for its own jigsaw blocks.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium.

### JIG-FREE-002: The free space that a candidate uses

- **Observer:** a player and a data pack.
- **Behavior:** let `J` be a jigsaw block of a parent piece, and let `T` be the block in front of
  `J`. The candidates of `J` use one of two free spaces:
  - When `T` is inside the box of the parent piece, they use the inner free space of the parent
    piece. The inner free space of a parent piece is made when the first jigsaw block of that
    parent piece needs it, and each later jigsaw block of the same parent piece uses the same one.
  - Else they use the free space that the parent piece got when it was attached. The start piece
    got the outer free space. A piece that the assembly attached got the free space that its own
    candidate used.
- A free space is one object. A change that a candidate makes to it is visible to each piece that
  shares it.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium.

### JIG-FREE-003: A candidate fits

- **Observer:** a player and a data pack.
- **Behavior:** let `C` be the box of a candidate. Let `D` be the region of `C` that is smaller by 0.25 on
  each of the six faces. The candidate fits when no point of `D` is outside the free space of
  JIG-FREE-002. A candidate that does not fit is rejected, and the free space does not change.
- The box `C` is the box of the candidate at its final y. When the structure sets the field
  `use_expansion_hack`, the assembly can make `C` larger first. That change is outside this document.
  `C` is the box after it.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium.

### JIG-FREE-004: The free space loses the box of an accepted candidate

- **Observer:** a player and a data pack. The layout of a structure depends on which later
  candidates still fit.
- **Behavior:** a candidate is accepted when both conditions are true:
  1. The candidate fits (JIG-FREE-003).
  2. The pool element of the candidate has no corner constraint, or the corner constraint accepts
     the box `C` (JIG-CNR-002).
- When the assembly accepts a candidate, the free space of JIG-FREE-002 loses the full region of
  `C`, not the smaller region `D`. The assembly then makes the piece and the junctions.
- The free space loses nothing for a candidate that is rejected. This includes a candidate that
  fits and that the corner constraint rejects. The next candidate of the same jigsaw block, and
  each later candidate of the structure, see that space as free.
- After an accepted candidate, the assembly goes on with the next jigsaw block of the parent piece.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium.

Note: no pool element of the data pack of the game has a corner constraint. For these elements,
condition 2 is always true, and the layout of a structure of the game does not depend on the order
of the two checks. A data pack that adds a corner constraint depends on JIG-FREE-004.

---

## 2. Corner constraint

### JIG-CNR-001: The data of a corner constraint

- **Observer:** a data pack. A wrong value gives a load error.
- **Behavior:** the field `corner_constraint` is optional. The pool elements
  `minecraft:single_pool_element`, `minecraft:legacy_single_pool_element`,
  `minecraft:list_pool_element` and `minecraft:feature_pool_element` accept it. The element
  `minecraft:empty_pool_element` has no corner constraint.
- The value is a list of 1 to 10 predicates. Each predicate has these fields:

| Field | Type | Default | Limits |
|-------|------|---------|--------|
| `density_function` | the id of a density function of the registry | required | an inline function is an error |
| `acceptable_density` | `{min_inclusive, max_inclusive}` of doubles | required | `min_inclusive` is at most `max_inclusive` |
| `padding` | int | 0 | 0 to 8 |
| `corners` | `all`, `top` or `bottom` | `all` | |
| `required_corners` | `{min_inclusive, max_inclusive}` of ints | required | each limit 1 to 8; `min_inclusive` is at most `max_inclusive` |

- A predicate with `corners` of `top` or `bottom` and a `max_inclusive` above 4 in
  `required_corners` is an error.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium.

### JIG-CNR-002: The test of a corner constraint

- **Observer:** a player and a data pack.
- **Behavior:** a corner constraint accepts a box when each of its predicates accepts the box.
- A predicate accepts a box `C` in these steps:
  1. Make the box `P` from `C`: each of `minX`, `minY` and `minZ` goes down by `padding`, and each
     of `maxX`, `maxY` and `maxZ` goes up by `padding`.
  2. Make the list of the corners of `P`, as block positions with the limits of `P`.
     `all` gives the 8 corners. `top` gives the 4 corners with `y` equal to `maxY`. `bottom` gives
     the 4 corners with `y` equal to `minY`.
  3. Sample the density function at each corner, at the integer block coordinates of the corner.
     The sample does not use a cache of a chunk.
  4. Count the corners where the density is at least `min_inclusive` and at most `max_inclusive` of
     `acceptable_density`.
  5. The predicate accepts the box when the count is at least `min_inclusive` and at most
     `max_inclusive` of `required_corners`.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium.

### JIG-CNR-003: The corner constraint of the start piece

- **Observer:** a player. A structure that the check rejects does not exist.
- **Behavior:** when the element of the start piece has a corner constraint, the constraint tests
  the box of the start piece. The test uses the box after the start piece moved to its ground
  height, and after the check of the padding of the dimension. When the constraint rejects the
  box, the structure has no start at that place. The assembly then adds no other piece.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium.

---

## 3. The jigsaw block

### JIG-GEN-001: The target pool is missing

- **Observer:** a player. The player sets a jigsaw block and presses the button that generates.
- **Behavior:** when the pool that the jigsaw block names is not in the registry of pools, the
  server generates nothing and logs an error. The world does not change.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium.

### JIG-GEN-002: A jigsaw block in a structure of a fixed type

- **Observer:** a player and a data pack. The block is in the generated world. The shipped templates
  have only `minecraft:netherrack` and `minecraft:air` as the `final_state` of such a block. Thus
  only a data pack shows the bullets Rotation and mirror, and Water.
- **Behavior:** a fixed type places all blocks of a piece. Then each jigsaw block of the template
  that has a compound becomes the block state of its `final_state`. The table below gives the
  result.
- **Processors:** the processors of the structure do not change this block state. The position
  also gets this block state when a processor removes the jigsaw block.
- **Rotation and mirror:** the rotation and the mirror of the piece give the position of the block.
  They do not change the block state. Example: `minecraft:oak_stairs[facing=east]` has `facing=east`
  in each rotation of the piece.
- **Water:** the placement does not waterlog this block state, also when the position had water. The
  property `waterlogged` has the value of the text, or the default value of the block. No other
  block of the piece takes water from this block state.
- **Compound:** the compound of the jigsaw block gives no data to the block that replaces it.
- **Load:** no row of the table fails the template or stops the start of the server.

| Jigsaw block of the template | Result |
|------------------------------|--------|
| `final_state` gives a block state | that block state |
| `final_state` is `minecraft:structure_void` | the block `minecraft:structure_void`; the world does not keep its block |
| no `final_state`, or a tag that is not a String | `minecraft:air` |
| `final_state` gives no block state | `minecraft:air` |
| no compound | the jigsaw block stays; the server places it as each other block of the template |

A `final_state` gives no block state in these cases: the empty string, an invalid name, an unknown
block, an unknown property and an invalid value of a property. A compound after the block state has
no effect.

Provenance: `black_box_confirmed` for the first row and the third row of the table, from
experiments on the vanilla server 26.4. The row `igloo` of
`tools/vanilla-server/experiments/block-entity-invalid/jigsaw.jsonl` records the first row. The record
for the third row is not in this repository. `source_suggested` for each other row and for the bullets
Processors, Rotation and mirror, and Water. Kind: semantic. Confidence: high, medium for the
`source_suggested` parts. The experiments E1 and E2 test these parts.

---

## Experiments

Each experiment starts the vanilla server with a data pack. These experiments did
not run.

**E1**, for JIG-GEN-002:

1. Replace each template of `data/minecraft/structure/ruined_portal/` with one row of blocks.
2. Put `minecraft:oak_stairs[facing=east]` first in the row, as a control block.
3. Add a jigsaw block with the `final_state` `minecraft:oak_stairs[facing=east]`.
4. Add one jigsaw block for each other row of the table of JIG-GEN-002.
5. Put a `minecraft:glass` between each two blocks of the row.
6. Add a jigsaw block with the `final_state` `minecraft:water` at the end of the row. Add
   `minecraft:oak_stairs` next to it, with no glass between them.
7. Send `tick freeze`, so that no water flows.
8. Send `place structure minecraft:ruined_portal_ocean` at 16 positions of an ocean.
9. Send `place structure minecraft:ruined_portal` at 16 positions on dry land.
10. Read each block of each row with `execute if block`.

The rule expects these results:

- In the ocean, the control block turns with the piece and has `waterlogged=true`.
- The stairs that replace the jigsaw block have `facing=east` and `waterlogged=false`.
- On dry land, the last `minecraft:oak_stairs` has `waterlogged=false`.
- Each other jigsaw block has the result of the table.

**E2**, for the bullet Processors of JIG-GEN-002:

1. Replace each template of `data/minecraft/structure/underwater_ruin/` with 64 blocks.
2. Use 32 blocks `minecraft:iron_block` and 32 jigsaw blocks with the `final_state`
   `minecraft:gold_block`.
3. Send `place structure minecraft:ocean_ruin_warm` at 16 positions of an ocean.
4. Count the blocks of each kind.

The rule expects 32 gold blocks for each piece, and fewer than 32 iron blocks for some pieces.

---

## Unresolved

None.
