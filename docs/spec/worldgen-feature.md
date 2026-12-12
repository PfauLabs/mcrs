# Feature placement: the update shape of a tree and the randomized integer provider

Version: see `assets/minecraft/version.json`.

This document states what a tree feature does after it placed its blocks, and how the block state
provider `minecraft:randomized_int` chooses a state. It does not state the shape of a trunk or of
foliage, the selection of positions, or the order of features in a step.

## 0. Conventions

### 0.1 Terms

- **Tree feature**: a configured feature of the type `minecraft:tree`.
- **Root cell**, **trunk cell**, **foliage cell**, **decoration cell**: a position at which the
  tree feature placed a block through its root placer, trunk placer, foliage placer or tree
  decorator. A position that the tree feature skips is not a cell. A position that a placer sets
  two times is one cell.
- **Bounds**: the smallest box that holds each root cell, trunk cell, foliage cell and decoration
  cell.
- **Update shape**: a set of positions inside the bounds. The positions are cells of the bounds.
- **Leaf distance**: the integer property `distance` of a block state. A block state that has no
  such property has no leaf distance. A block with the block tag `minecraft:prevents_nearby_leaf_decay`
  has the leaf distance 0 for this document.
- **Shape update**: the call that gives a block state the change of a neighbour, in a direction.
  It returns a new state of the block. A leaf block returns its own state, and can schedule a tick.
- **Property range**: the integers from the lowest to the highest value of an integer property.

### 0.2 Provenance and confidence

The labels of `registry.md`, section 0.3, apply. The kinds of rule are those of `README.md`,
section "Semantics, not accidents".

### 0.3 ID prefixes

| Prefix | Subject |
|--------|---------|
| `FEA-TRE` | the update shape of a tree |
| `FEA-BSP` | block state providers |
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

## Unresolved

None.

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
