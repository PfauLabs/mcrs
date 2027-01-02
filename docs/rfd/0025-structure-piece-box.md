# RFD 25: A box type for the pieces of a structure

- Authors: andreypfau
- State: published
- Labels: crate, core, worldgen, structure

This RFD gives the structure crates a geometry type of their own, `PieceBox`. It is one of the two
designs that ruling 2 of RFD 23 asks for. The sibling is RFD 24, which gives the light engine its
geometry type, `FieldArea`. `PieceBox` takes `moved`, `y_span`, `encapsulating` and `corners` from
`BoundingBox`.
After both RFDs, `BoundingBox` shows 7 functions, and step 9 of RFD 23 can run. Read this RFD
before you add a box function to a worldgen crate, or a function to `BoundingBox`.

The author read the code on the branch `deslop-rfd-piecebox` at commit `d8ac7c0ff`. Each count is
a `grep` result at that commit. No scratch copy of the workspace holds the design. Each number
"after" is arithmetic on the lists of this RFD. No test ran.

## Problem

`BoundingBox` of `mcrs_minecraft_core` serves two domains with one list of functions. RFD 23
leaves it with 13 functions, and the limit of the lint is 7. Ruling 2 of RFD 23 chooses option D:
each domain gets a type of its own, and `BoundingBox` keeps the functions that both domains call.

- Four of the 13 functions have callers only in the structure crates, or one caller there.
- A box in the structure crates has two different meanings today. One meaning is a body: a piece
  that has a height and that moves. The other meaning is a region: a clip, a union, a reach.
  One type holds both, so its list holds the functions of both.
- The finding `shallow-module mcrs_minecraft_core` stays open until both designs merge.

## What is known

### The method of the counts

Each count comes from this procedure. `grep -rl BoundingBox crates --include='*.rs'` gives the
files. The file of the type and each file below a `tests/` directory are not counted. In each
other file, the lines before the first `#[cfg(test)]` are production code. A call is a line that
holds `.name(` or `::name(`. The author read each line of `contains` and `union`, because other
types have functions with these names.

The procedure gives the numbers of RFD 23 for `moved` (28), `center` (8), `y_span` (6),
`from_corners` (4), `encapsulating` (1) and `corners` (1 and 1).

### The structure crates

Six crates of the worldgen group name `BoundingBox`, on 224 lines, tests included
(`grep -c BoundingBox`):

| Crate | Layer directory | Use |
|-|-|-|
| `mcrs_minecraft_worldgen_structure` | `crates/data/worldgen` | It owns the pieces, their assembly and their saved form |
| `mcrs_minecraft_worldgen_structure_place` | `crates/rules/worldgen` | It writes a piece into a volume, inside a clip |
| `mcrs_minecraft_worldgen_generator` | `crates/rules/worldgen` | It indexes the starts and places them and one template feature |
| `mcrs_minecraft_worldgen` | `crates/rules/worldgen` | The terrain adaptation reads the boxes of the pieces |
| `mcrs_minecraft_worldgen_feature` | `crates/data/feature` | It gives the box of a placed template, and holds a clip |
| `mcrs_minecraft_worldgen_feature_place` | `crates/rules/worldgen` | It holds a clip |

`mcrs_minecraft_worldgen_structure` depends on `mcrs_minecraft_worldgen_feature`. The four rules
crates depend on `mcrs_minecraft_worldgen_structure`.

### The callers

Production calls of the functions that only the structure crates need:

| Function | Calls | Where |
|-|-|-|
| `moved` | 28 | `worldgen_structure` 24, `worldgen_generator` 3, `worldgen_feature` 1 |
| `y_span` | 6 | `worldgen_structure` 6 |
| `encapsulating` | 1 | `worldgen_structure` 1 |
| `corners` | 2 | `worldgen_generator` 1, `light_engine` 1 |

- 20 of the 24 calls of `moved` in `worldgen_structure` are one statement: a piece that moves
  gives its box the same delta.
- The 3 calls of `moved` in `worldgen_generator` lift a piece to its saved height.
- The call of `moved` in `worldgen_feature` builds the box of a template and then moves it to its
  position.
- The 6 calls of `y_span` ask for the height of a piece or of a set of pieces.
- The call of `encapsulating` gives a piece a larger height. The point that it adds has the `x`
  and the `z` of the lower corner.
- The call of `corners` in `worldgen_generator` reads the eight corner blocks of a placed template
  of a fossil feature.
- The call of `corners` in `light_engine` is `region.rs`, line 169. RFD 23 gives a replacement
  for it in section "The block box".

Production calls in the six crates of the functions that both domains call:

| Function | Calls | Where |
|-|-|-|
| `is_inside` | 23 | `worldgen_structure_place` 19, `worldgen_structure` 2, `worldgen_feature` 1, `worldgen_feature_place` 1 |
| `intersects` | 12 | `worldgen` 5, `worldgen_structure` 4, `worldgen_generator` 3 |
| `center` | 8 | `worldgen_structure_place` 4, `worldgen_structure` 2, `worldgen_generator` 2 |
| `union` | 6 | 3 calls, and 3 uses as `BoundingBox::union` in a fold |
| `inflated` | 2 | `worldgen_structure` 1, `worldgen` 1 |
| `contains` | 2 | `worldgen_structure` 1, `worldgen` 1 |
| `from_corners` | 4 | `worldgen_structure` 3, `worldgen_feature` 1 |
| `point` | 4 | `worldgen_structure` 2, `worldgen` 2 |

- The receiver of 19 of the 23 calls of `is_inside` is a clip.
- The author read each of the 61 lines. In 25 to 35 of them, the receiver or the argument is the
  box of a piece. This number is an estimate: the type of a local variable is not in the line.

### The fields and the free functions

- The fields `min` and `max` of `BoundingBox` are public. A name-based `grep` over `src/` of four
  crates finds about 168 reads of them: 99 of `min` and 69 of `max`. 34 of the reads of `max`
  are outside `worldgen_structure`. The pattern reads the names of local variables, so the number
  is an estimate.
- `worldgen_structure` holds five public free functions that name `BoundingBox`. The table gives
  their production callers.

| Function | Callers in the crate | Callers outside |
|-|-|-|
| `world_pos` | 4 | `worldgen_structure_place` 4 |
| `orient_box` | 7 | 0 |
| `orient_box_at` | 6 | 0 |
| `find_collision` | 6 | 0 |
| `element_bounds` | 4 | 0 |

- `bounding_box` of `worldgen_feature` gives the box of a placed template. It has 8 production
  callers in `worldgen_structure` and 2 in `worldgen_generator`.
- `deslop-please mcrs_minecraft_worldgen_structure` reports "ok" today. The baseline holds no
  `shallow-module` line for a worldgen crate.
- A free function that names a type of its crate is on the list of that type. RFD 23 gives this
  rule in section "The check of the lint".
- The author read RFD 24 on the branch `deslop-rfd-lightbox` at commit `6a91afb5e`. Its state is
  published. Its step 3 replaces the call of `corners` in `light_engine` with one question to the
  influence. Its steps 3 and 4 remove `section_aligned`, `clamp_y`, `distance_to` and `cells`.
- The 6 callers of `find_collision` each give the box of a candidate piece as the probe. The one
  production caller of the free space test of the jigsaw assembly gives the box of a candidate
  piece.

## Determination

The maintainer delegated the design decisions of this work to the coordinator. The coordinator
approved in advance a design that keeps each rule of RFD 23. The author proposes each point of
this section and finds no point that needs a ruling.

1. **A box in the structure crates is a body or a region.** A body is one piece, one placed
   template, or a set of pieces that moves as one. A region is a clip, a union with a margin, a
   free space, an area or a reach. A body has a height and moves. A region has neither.
2. **A body is a `PieceBox`. A region stays a `BoundingBox`.** `PieceBox` is a type of
   `mcrs_minecraft_worldgen_structure`. That crate owns the pieces, and each user of a piece
   depends on it.
3. **`PieceBox` holds the same data as `BoundingBox`: the fields `min` and `max`.** The saved form
   of a piece is these six numbers, and about 168 reads name the two fields. The reason for a
   second type is point 1, not a difference of data.
4. **`PieceBox` shows no function that `BoundingBox` shows.** A body reaches `intersects`,
   `contains`, `is_inside`, `union`, `inflated` and `center` through `PieceBox::block_box`. No
   `From` and no `Deref` connect the two types (RFD 23, determination 3).
5. **The four body functions are methods of `PieceBox`.** `moved` and `corners` keep their names.
   `y_span` becomes `height`. `encapsulating` becomes `with_height`. Each is a property of a body,
   so determination 2 of RFD 23 holds: no property becomes a free function of a user crate.
6. **`BoundingBox` loses `moved`, `y_span`, `encapsulating` and `corners`.** The pull request that
   moves the last caller of a function deletes the function.
7. **`worldgen_feature` does not name `PieceBox`.** It is below `worldgen_structure`. Its one call
   of `moved` ends: the function builds the box from two corners that hold the position.
8. **The free functions of `worldgen_structure` stay free functions.** This RFD changes the type
   in their signatures and nothing else.

## Proposal

### The type

`PieceBox` is in `crates/data/worldgen/mcrs_minecraft_worldgen_structure/src/piece_box.rs`. The
crate root re-exports it. The crate keeps its layer and its dependencies. The type has the derives
of `BoundingBox`: `Copy`, `Clone`, `PartialEq`, `Eq`, `Debug`.

```rust
pub struct PieceBox {
    pub min: BlockPos,
    pub max: BlockPos,
}

impl PieceBox {
    pub fn new(extent: BoundingBox) -> Self;
    pub fn block_box(self) -> BoundingBox;
    pub fn moved(self, delta: IVec3) -> Self;
    pub fn height(self) -> i32;
    pub fn with_height(self, height: i32) -> Self;
    pub fn corners(self) -> [BlockPos; 8];
}
```

| Function | Result | Replaces |
|-|-|-|
| `new(extent)` | The body that fills `extent` | A struct literal of `BoundingBox` where the value is a body |
| `block_box()` | The region that the body fills | No function. It is the one path to the shared functions |
| `moved(delta)` | The body with `delta` added to both corners | `BoundingBox::moved` |
| `height()` | `max.y - min.y + 1` | `BoundingBox::y_span` |
| `with_height(height)` | The body with the same `min`, and `max.y = min.y + height - 1` | `BoundingBox::encapsulating` |
| `corners()` | The eight corners, in the order of today | `BoundingBox::corners` |

- The one caller of `encapsulating` computes `new_size`, which is not less than `max.y - min.y`.
  It then adds the point `(min.x, min.y + new_size, min.z)`. The result is
  `with_height(new_size + 1)`. The author checked this arithmetic by hand.
- The order of `corners` does not change. The one caller counts corners, so the order has no
  effect there.
- A body with one block is `PieceBox { min: p, max: p }`. `PieceBox` gets no `point` function.

### Which value has which type

| Value | Type |
|-|-|
| The field `bounds` of each piece, the entrances of a mineshaft room, the rooms of a monument | `PieceBox` |
| The result of `Piece::bounds`, of `Boxed::bounds`, of `orient_box`, of `orient_box_at` and of `element_bounds` | `PieceBox` |
| The parameter `bounds` of `world_pos`, and the field `bounds` of the canvas of `worldgen_structure_place` | `PieceBox` |
| The result of `union_of`: a set of pieces that moves as one | `PieceBox` |
| The parameter `probe` of `find_collision`, and the candidate of the free space test of the jigsaw assembly | `PieceBox` |
| The boxes of the pieces that the after-place step of the mansion reads | `PieceBox` |
| The field `bounds` of a start, which is a union with a margin | `BoundingBox` |
| A clip, a free space of the jigsaw assembly and its holes, a footprint, an area, a reach | `BoundingBox` |
| The result of `bounding_box` of `worldgen_feature` | `BoundingBox`. A caller that holds a body writes `PieceBox::new(..)` |

- A function that takes a body and asks a shared question converts one time, inside the function.
  `find_collision` is the example: its 6 callers do not change.
- The fossil feature of `worldgen_generator` places one template. That is a body, so the caller
  writes `PieceBox::new(bounding_box(..)).corners()`.
- `bounding_box` of `worldgen_feature` builds its result as
  `BoundingBox::from_corners(a + position, b + position)`. The result is the same: the minimum
  and the maximum of each axis move by the same number.
- The saved form of a piece does not change. The two private functions of `piece_nbt.rs` read and
  write `min` and `max` of a `PieceBox`.
  Superseded in part: no code reads a piece back from its saved form, because generation plans each
  start again from the seed. The function that read the box is gone; `box_array` still writes it.

### The cost at the call sites

- 25 to 35 production lines get `.block_box()`. They are the calls of a shared function with a
  body as the receiver or as the argument. A line that compares two bodies gets it two times.
- About 12 production sites get `PieceBox::new(..)`: the 10 callers of `bounding_box`, and the
  places that fold a union into a body.
- The about 168 field reads do not change. A struct literal of a body changes its type name.
- No call of a clip changes. The 19 calls of `clip.is_inside` stay as they are.

### The counts

The list of `PieceBox` in `mcrs_minecraft_worldgen_structure`, by the rules of the lint:

| Function | Kind | Caller outside the crate |
|-|-|-|
| `new` | method | `worldgen_generator` |
| `block_box` | method | `worldgen_structure_place`, `worldgen_generator`, `worldgen` |
| `moved` | method | `worldgen_generator` |
| `corners` | method | `worldgen_generator` |
| `world_pos` | free function | `worldgen_structure_place` |
| `height`, `with_height` | method | none |
| `orient_box`, `orient_box_at`, `element_bounds`, `find_collision` | free function | none |

`PieceBox` shows 5 functions and hides 6 in the full count. The call of `corners` is in a chain,
so the lint lists it as hidden: the lint count is 4 shown. The limit is 7.

The list of `BoundingBox`, from the 13 functions that RFD 23 leaves:

| Change | Functions | Count |
|-|-|-|
| RFD 23, the four changes | `from_corners`, `moved`, `inflated`, `union`, `intersects`, `contains`, `is_inside`, `center`, `corners`, `y_span`, `cells`, `section_aligned`, `clamp_y` | 13 |
| This RFD | `moved` and `y_span` end. `corners` loses its caller in `worldgen_generator` | 11 |
| RFD 24, steps 3 and 4 | `cells`, `section_aligned` and `clamp_y` end. `corners` loses its caller in `light_engine`, and ends | 7 |

The 7 functions are `from_corners`, `inflated`, `union`, `intersects`, `contains`, `is_inside`
and `center`. This is the list of option D of RFD 23, and RFD 24 gives the same list.

- The table is arithmetic. It is not the order of the merges. Step 9 of RFD 23 applies the four
  changes last, and RFD 24 gives the count at each merge.
- RFD 23 replaces `encapsulating(p)` with `union(BoundingBox::from_corners(p, p))`. This RFD
  removes its one caller instead. The count of RFD 23 does not change.
- The number 7 has three conditions: step 2 of this RFD, steps 3 and 4 of RFD 24, and step 9 of
  RFD 23. `corners` ends only when its two callers are gone, one by each RFD.
- The two designs share no type. Each can merge first.

### What a user gets

- A reader of `BoundingBox` learns 7 names. Each name is a question about a region.
- A signature in a structure crate says which meaning a box has. A function that takes a clip
  cannot receive a piece by accident.
- A user that takes `mcrs_minecraft_core` alone loses `moved`, `y_span` and `corners`. The fields
  are public, so the user can compute each of them.

## Migration

Each step is one pull request with one commit. Each step is a `refactor`: it changes no behaviour.
Each commit builds, passes `cargo nextest run` for the crates that it touches, and passes
`cargo run -p xtask -- commit`. The steps are part of the third migration of RFD 23, which holds
its steps 5 to 9. They come before its step 9. They do not open a fourth migration.

1. **This RFD.**
2. **The type and its callers.** Add `PieceBox` to `mcrs_minecraft_worldgen_structure`. Change
   each value of section "Which value has which type" in the six crates. Change `bounding_box` of
   `worldgen_feature`. Delete `moved`, `y_span` and `encapsulating` from `BoundingBox`. All six
   crates have the prefix `mcrs_minecraft_worldgen`, so the step is one crate group.
3. **The last function.** Delete `BoundingBox::corners`. This deletion is part of step 2 when
   step 3 of RFD 24 merged first. If not, it is part of step 3 of RFD 24.

Step 2 cannot be smaller. The type of `Piece::bounds` changes for each caller at one time.

The check of step 2:

- `grep -rnE '\.(moved|y_span|encapsulating)\(' crates --include='*.rs'` finds a call only where
  the receiver is a `PieceBox`, and no call of `y_span` or `encapsulating`;
- `deslop-please mcrs_minecraft_worldgen_structure` reports "ok";
- `cargo nextest run` passes for the six crates, then `cargo nextest run --workspace` passes.

**Expected changes of the baseline.**

- The baseline gets no new line. No step adds an `allow` entry or an `#[expect]`.
- The line `wide-directory crates/data/worldgen/mcrs_minecraft_worldgen_structure/src/` is in the
  baseline today. `piece_box.rs` adds one entry to that directory. The cut of that directory is
  not part of this RFD.
- The line `shallow-module mcrs_minecraft_core` goes in step 9 of RFD 23, not here.

## Options not chosen

- **A box as an origin and a size.** The height is then a field, and a move is one addition. The
  69 reads of `max` become computed values, 34 of them outside `worldgen_structure`. A `refactor`
  step must change no behaviour, and each such read is a place for an error of one block. The
  saved form of a piece is the two corners.
- **A type that holds a `BoundingBox` in one public field.** It needs no `new` and no
  `block_box`. Each of the about 168 field reads gets one more name, and each struct literal gets
  one more level.
- **`PieceBox` with the shared functions too.** `intersects`, `contains` and four others then
  have two homes. `AGENTS.md` allows one way to do one thing.
- **`From<BoundingBox>` and `Deref`.** RFD 23, determination 3, forbids a trait `impl` that
  replaces a named function.
- **A box with an orientation.** `world_pos`, `orient_box` and `orient_box_at` then become
  methods, and the canvas holds one field. Of the 16 piece types, 6 hold an orientation and 8
  hold a rotation. That is a larger design. It can come later, on this type.
- **The type in `mcrs_minecraft_worldgen_feature`.** `bounding_box` can then return it. A feature
  crate then owns a type of the pieces, and a piece that code builds uses no template.
- **`height` and the corner loop written at each call site from the public fields.** That moves
  a property of the box into a user crate. Determination 2 of RFD 23 forbids it.
- **`including(pos)` for the one caller of `encapsulating`.** A body does not grow by a point.
  The caller sets a height, and `with_height` says that.
- **`world_pos` as a method in this RFD.** It is a rename of 8 production calls and more calls in
  tests. No count needs it.

## What would reopen this

- RFD 24 changes and keeps the call of `corners` in `light_engine`. `BoundingBox` then shows 8
  functions, and the two RFDs need a common answer.
- The list of `PieceBox` gets a sixth and a seventh shown function. It is at 5 of 7.
- Step 2 needs more than about 50 calls of `block_box`. The cut between a body and a region is
  then in the wrong place. Stop and report the count.
- A crate below `mcrs_minecraft_worldgen_structure` needs `moved` or `height` for a body. The
  type then needs a lower home, and that is a new decision.
- A parity test of a structure fails after step 2. The step changes no behaviour, so the cause is
  a defect of the step.
- `deslop-please` reports a finding after a step. Stop and report it. Do not add an allow line.

## Open questions

None.

## Objections

The review pass of RFD 1 has not run. A second agent that did not write this RFD reads it. Its
objections go here.

## References

- RFD 1: Requests for Discussion. `docs/rfd/0001-requests-for-discussion.md`.
- RFD 23: Narrow the interfaces of the core, numeric and voxel crates, determinations 2, 3 and 12,
  section "The block box", ruling 2 and step 9.
  `docs/rfd/0023-core-numeric-voxel-interfaces.md`.
- RFD 24: Give the light engine a field area in section coordinates. It is the sibling of this
  RFD under ruling 2. `docs/rfd/0024-light-field-area.md`, on the branch `deslop-rfd-lightbox`.
- `.deslop-please.allow`: the baseline.

## Status

2026-12-07: the author proposes this RFD under ruling 2 of RFD 23. The coordinator approved in
advance a design that keeps each rule of RFD 23, so the state is published. Step 2 can start.
Step 9 of RFD 23 waits for this RFD and for RFD 24.
