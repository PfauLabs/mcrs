# RFD 24: Give the light engine a field area in section coordinates

- Authors: andreypfau
- State: discussion
- Labels: crate, core, light

This RFD gives the light engine a geometry type of its own, `FieldArea`. It applies ruling 2 of
RFD 23, option D, for the light engine. `FieldArea` is the box of whole sections that one light
job reads and writes. `BoundingBox` then loses `section_aligned`, `clamp_y` and `distance_to`, and
the light engine stops its call of `corners`. One call of `cells` does not fit option D as RFD 23
states it, and it needs a ruling: section "Open questions". Read this RFD before you change the
light queue, the layout of a light field, or a function of `BoundingBox`.

RFD 25 is the sibling. It gives the structure crates the geometry of a piece. This RFD does not
design it.

The author read the code on the branch `deslop-rfd-lightbox` at commit `d8ac7c0ff`. Each count is
a measurement at that commit. Each statement "equal" in this RFD is reasoning on the code. No
scratch copy of the workspace holds the design, and no test ran.

## Problem

`BoundingBox` of `mcrs_minecraft_core` is a box in block coordinates. RFD 23 found 17 functions
of it with a caller outside the crate, and 13 after its four changes. The limit of the lint is 7.

The light engine is the only caller of four of the 13 in some form:

- `section_aligned` rounds a block box out to whole sections.
- `clamp_y` cuts a block box to a range of `y`.
- `cells` counts the blocks of a box.
- `corners` gives the eight corners. The light engine has one of its two callers.

The light engine does not work on a block box. A light job works on whole sections. The queue
rounds a block box to sections, and then compares and counts the result as a block box. So the
core type holds the functions of a region that only the light engine has.

## What is known

### The calls of the light engine

The command, for each function `f`:

```
grep -rnI "\.f(\|BoundingBox::f" crates tools examples --include='*.rs'
```

The author read each hit of the light crates. For `cells`, `corners` and `of_section` the author
also read each hit of the other crates. The table counts the calls whose receiver is a
`BoundingBox`. "Production" is `src/` of `mcrs_minecraft_light_engine` and `mcrs_minecraft_vanilla_light`
outside test modules.

| Function | Production | Tests | Where |
|-|-|-|-|
| `section_aligned` | 2 | 4 | `queue.rs` 182 and 202; `tests/it/batching.rs` |
| `clamp_y` | 1 | 0 | `epoch.rs` 597 |
| `cells` | 2 | 1 | `queue.rs` 203, `region.rs` 150; `tests/it/batching.rs` |
| `corners` | 1 | 0 | `region.rs` 169 |
| `distance_to` | 1 | 0 | `region.rs` 53 |
| `of_section` | 9 | 3 | `epoch.rs` 6, `field.rs` 2, `region.rs` 1; tests of `light_color` |
| `point` | 1 | 0 | `region.rs` 49 |
| `inflated` | 4 | 3 | `region.rs`, `queue.rs` 2, `epoch.rs` |
| `union` | 4 | 1 | `field.rs`, `queue.rs` 2, `region.rs` |
| `intersects` | 5 | 1 | `queue.rs`, `region.rs` 3, `light_stage.rs` |
| `contains` | 2 | 0 | `region.rs` |
| `is_inside` | 1 | 0 | `region.rs` 71 |

- RFD 23 counts 1 call of `section_aligned`. This RFD counts 2. Each other count agrees.
- No crate outside the light engine calls `section_aligned`, `clamp_y`, `cells` or `distance_to`
  of `BoundingBox`. Each other hit of `.cells()` has a partition or a patch of a structure as
  its receiver. Each other hit of `.corners()` but one has a receiver of another type.
- `corners` has one more caller: `worldgen_generator`, `generator.rs` 496, one call.
- `mesh` calls `of_section` once, in a test module.

### The regions of the light engine

The light engine holds five kinds of region. Each one is a `BoundingBox` today.

| Region | Unit | Built by | Asked for |
|-|-|-|-|
| The core of an `Influence` | blocks | `point`, `of_section`, a literal | `distance_to`, `inflated` |
| The bounds of the work of a column | blocks | `union` of the bounds of each influence | `union`, `inflated` |
| The field of a batch, in the queue | sections | `inflated(1).section_aligned()` | `cells`, `intersects`, the height |
| The area of a job | sections | `inflated(1).clamp_y(..)`, then `FieldLayout::covering` | `intersects` |
| The erased box of a plan | blocks | `union` of the bounds of each influence | `is_inside`, `contains`, `intersects` |

More facts:

- `FieldLayout` already holds a region in section coordinates: an origin and three sizes. It
  converts that region back to a `BoundingBox` in `block_bounds()` and to a `SectionBox` in
  `section_box()`.
- `LightJob::area()` returns `block_bounds()`. `mcrs_minecraft_vanilla_light` keeps it for each job
  in flight, gives the list to `LightQueue::drain_batches` as `avoid`, and calls `intersects` on
  it. Its function `ring_area` builds one more such box from a literal.
- `SectionBox` of `mcrs_minecraft_volume` has two public corners, `covering`, `contains`, `iter`,
  `len` and `is_empty`. The author found no production call of these functions outside that crate.
  `mcrs_minecraft_engine_world` holds a private struct with the same name.
- `FieldLayout::cell_count` is a product of `i32` values. `BoundingBox::cells` is a saturating
  product of `u64` values. The queue calls the second one on a candidate that can be too large.
- The call of `cells` in `region.rs` is not on a field. `Regions::erase_plan` adds the cells of
  `influence.bounds()` for each influence. That box is the core with 15 blocks added on each
  side. It is not aligned to sections. The sum is the marking cost. The plan erases the full box
  when the marking cost is not less than the cells of the field.
- `Regions::meets` asks an influence for each of the eight corners of a section.
- The minimum `y` of the light range is a multiple of 16, and its maximum is one less than a
  multiple of 16. `LightBounds::light_sections()` gives the same range in sections.
- `deslop-please mcrs_minecraft_light_engine` reports "ok", and so does
  `deslop-please mcrs_minecraft_vanilla_light`. The author did not print the lists of the two
  crates.
- `src/` of `mcrs_minecraft_light_engine` holds 11 entries.

## Determination

The coordinator approved in advance a design that keeps each rule of RFD 23. Points 1 to 8 are
that design, as the author proposes it. Point 9 needs a ruling.

1. **The field is a type of the light engine.** `FieldArea` is a closed box of whole sections.
   It lives in `mcrs_minecraft_light_engine`. No new crate.
2. **`FieldArea` holds its two corners as `SectionPos`, in private fields.** It takes the place
   of the origin and the far corner that `FieldLayout` holds today. So the light engine has one
   region in section coordinates before and after this RFD.
3. **`FieldLayout` holds one `FieldArea`.** `FieldLayout::new(area)` replaces
   `FieldLayout::covering(blocks)`. `FieldLayout::area()` replaces `block_bounds()`.
4. **The queue, the job and the light stage hold a `FieldArea`.** A field never goes back to
   block coordinates.
5. **A block region stays a `BoundingBox`.** The core of an influence, the bounds of the work of
   a column and the erased box of a plan are in blocks. A block edit is a point, and the reach of
   light is 15 blocks. These regions call only functions that the structure crates also call.
6. **The margin of one block stays at the caller.** A caller writes
   `FieldArea::covering(blocks.inflated(1))`. Three tests build a field with no margin.
7. **`Influence` answers for a section in one question.** `Influence::encloses(section)` replaces
   the test of eight corners. The Manhattan distance becomes a private function of `Influence`,
   as RFD 23 states in section "The block box".
8. **`BoundingBox` loses a function in the pull request that moves its last caller.**
   `section_aligned`, `clamp_y` and `distance_to` end in this way.
9. **The marking cost needs a ruling.** After points 1 to 8, `BoundingBox::cells` has one caller,
   and that caller counts blocks. Section "Open questions" gives the two answers.

## Proposal

### The type

File `crates/rules/world/mcrs_minecraft_light_engine/src/field_area.rs`. The directory then holds
12 entries. The prelude of the crate exports `FieldArea`.

```rust
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub struct FieldArea { /* two SectionPos corners, private */ }

impl FieldArea {
    pub fn covering(blocks: BoundingBox) -> Self;
    pub fn overlaps(self, other: Self) -> bool;
    pub fn cells(self) -> u64;
    pub(crate) fn within(self, bounds: LightBounds) -> Self;
    pub(crate) fn height(self) -> u64;
}
```

| Function | Result | Replaces |
|-|-|-|
| `covering(blocks)` | The sections that hold the two corners of the block box | `section_aligned` |
| `overlaps(other)` | True when the two areas share a section. It is the comparison of `intersects`, on section corners | `intersects` of two aligned boxes |
| `cells()` | The count of block cells, as a saturating product | `cells` of an aligned box |
| `within(bounds)` | The area with its section `y` cut to `bounds.light_sections()` | `clamp_y` |
| `height()` | The count of section layers, 0 for an inverted area | the read of two `y` fields in `reach`, which gives blocks |

- `cells` computes each size in `i64` and multiplies in `u64`. It never panics.
- An area can be inverted: `within` gives such an area when the range does not meet it. Its
  count of cells is 0. `overlaps` gives it the result that `intersects` gives the block box
  today.
- `reach` reads a height in blocks today and multiplies it by 256. With `height()` it multiplies
  the count of layers, 1 at the minimum, by 4096. The stack is the same number.
- `FieldLayout` reads the corners inside the crate. `FieldLayout::section_box()` stays and gives
  the `SectionBox` that a snapshot of a volume takes.

### The signatures that change

| Item | Today | After |
|-|-|-|
| `FieldLayout::covering(area: BoundingBox)` | public | `FieldLayout::new(area: FieldArea)` |
| `FieldLayout::block_bounds() -> BoundingBox` | public | `FieldLayout::area() -> FieldArea` |
| `LightJob::area()` | `BoundingBox` | `FieldArea` |
| `LightQueue::drain_batches(.., avoid, ..)` | `&[BoundingBox]` | `&[FieldArea]` |
| the test of corners in `Regions::meets` | `corners()` and 8 calls of `contains` | `pub(crate) Influence::encloses(section: BoundingBox) -> bool` |
| the distance in `Influence::contains` | `BoundingBox::distance_to` | a private function of `Influence` |

The names that a user outside the crate sees are `FieldArea`, `covering`, `overlaps`, `cells`,
`FieldLayout::new` and `FieldLayout::area`. Production code outside the crate calls two functions
of `FieldArea`: `covering` in `ring_area`, and `overlaps` in the light stage. An integration test
calls `cells`.

### The call sites

- The queue: `area.inflated(1).section_aligned()` becomes `FieldArea::covering(area.inflated(1))`,
  at two places. `collides` calls `overlaps`. `reach` calls `height`, with the factor above.
- `LightWorld::prepare_batch`: the area is
  `FieldArea::covering(influenced.inflated(1)).within(self.bounds())`.
- The light stage: `ring_area` keeps its literal and gives it to `FieldArea::covering`. Its
  saturating arithmetic does not change.
- `Regions::meets`: `influence.encloses(section)`.

### Why each result is equal

- **Alignment.** The section of a block coordinate is its floor division by 16. `covering` takes
  the sections of the two corners. `section_aligned` gives the block box of the same two sections.
- **The cut in `y`.** Floor division keeps order, so it commutes with `min` and `max`. The limits
  of the light range are the limits of `light_sections()` in blocks. So a cut in blocks before
  the alignment gives the same sections as a cut in sections after it, for each `y`.
- **The count.** Each side of an aligned box is 16 times its count of sections. So the product
  of the block sides is the count of sections times 4096.
- **The corners.** The Manhattan distance is a sum of one term for each axis. Its maximum on a
  box is the sum of the maximum of each term. So one test of the farthest corner is the test of
  all eight.
- **One difference without a caller.** `section_aligned` makes an inverted box valid, and
  `covering` keeps it inverted. Each box that the queue aligns is a union of bounds, and each
  bound is a core with 15 blocks added. No such box is inverted.

### The counts of `BoundingBox`

The full count is the count of functions with a caller outside the crate.

| Moment | Answer A | Answer B | Functions that end |
|-|-|-|-|
| Today | 17 | 17 | |
| After step 4 of this RFD | 13 | 14 | `section_aligned`, `clamp_y`, `distance_to`; `cells` with answer A |
| Then after step 9 of RFD 23 | 10 | 11 | `point`, `encapsulating`, `of_section` |
| Then after RFD 25, when it removes `moved`, `y_span` and `corners` | 7 | 8 | |

The steps of this RFD come before step 9 of RFD 23. RFD 23 gives 13 as the count after its four
changes alone. The last row needs both conditions: step 9 of RFD 23, and the three removals of
RFD 25.

- The 7 are `from_corners`, `inflated`, `union`, `intersects`, `contains`, `is_inside` and
  `center`. The light engine calls the first six.
- `corners` keeps its caller in `worldgen_generator`, so it ends only with RFD 25.
- This RFD takes `distance_to` from the four changes of RFD 23, because its caller is `Influence`.
  It leaves `point`, `encapsulating` and `of_section` to step 9 of RFD 23: `SectionPos::blocks`
  needs the box in `mcrs_voxel`.
- The lint does not see `section_aligned` and `clamp_y`, as RFD 23 explains. So the lint count
  is the full count of each row after step 4: 13, 10 and 7 with answer A.

### What a user gets

- A reader of `BoundingBox` finds no function that only a light job needs.
- A user of the light queue cannot give it a box that is not aligned.
- `Regions::meets` computes one distance for a section, not eight. No step adds an allocation.
- No rule of the game changes, so parity does not change.

## Migration

Each step is one pull request with one commit. Each step is a `refactor`: it changes no
behaviour. Each commit builds, passes `cargo nextest run` for the crates that it touches, and
passes `cargo run -p xtask -- commit`. The steps are part of the migration of steps 5 to 9 of
RFD 23. They come before its step 9. No new migration opens.

1. **This RFD.**
2. **The field area.** Add `FieldArea`. Change `FieldLayout`, `LightJob::area`, the queue, the
   light stage and the tests of `light_engine` and `light_color` in the same pull request. Remove
   `section_aligned` and `clamp_y` from `BoundingBox`.
3. **The influence.** Add `Influence::encloses` and the private distance. Remove `distance_to` from
   `BoundingBox`. `is_inside` then compares the position with the two corners. No private
   distance stays in the core crate.
4. **The marking cost.** Apply the answer to the open question. With answer A, remove `cells`
   from `BoundingBox`.

The tests:

- The test of the core crate for outward rounding at negative coordinates moves to `FieldArea`.
  It states the expected count of cells as a number: the box from (-1, 3, 17) to (0, 20, 17)
  gives 4 sections, 16384 cells.
- The test `the_queue_and_the_field_agree_on_what_an_area_costs` keeps two different sides:
  `FieldLayout::cell_count`, the `i32` product, and `FieldArea::cells`, the saturating product.
  Each row also states the expected number. The implementation of one side does not call the
  other.
- A unit test gives an area above the light range to `within`. The result has 0 cells. It takes
  the place of the core test of an inverted box, if `cells` ends.
- The core test of the distance has two assertions. The assertion on the distance moves to
  `Influence` with the function. The assertion on `is_inside` stays in the core crate.

The check of the last step:

- `grep -rn "section_aligned\|clamp_y\|distance_to" crates --include='*.rs'` gives no line of a
  `BoundingBox`;
- `deslop-please mcrs_minecraft_light_engine` and `deslop-please mcrs_minecraft_vanilla_light`
  report "ok";
- `.deslop-please.allow` gets no new line, and no step adds an `#[expect]`;
- `cargo nextest run --workspace` passes.

A step stops when `deslop-please` reports a new finding. Do not add an allow line.

## Options not chosen

- **More functions for `SectionBox` of `mcrs_minecraft_volume`.** Ruling 2 of RFD 23 asks for a
  type of the light engine. `SectionBox` is the region of a visit of a volume. With `overlaps`,
  the cut and the count it becomes a second wide box that two domains share. The light range and
  the budget of cells are rules of light.
- **`FieldArea` as a wrapper of `SectionBox`.** The overlap is then a computation on the fields
  of a type of another crate. That is the move that determination 2 of RFD 23 refuses.
- **`FieldLayout` as the area.** It has 11 public functions of an index. The light stage needs
  one question, the overlap, and would then hold a full layout for each job.
- **A constructor with the margin of one block inside.** Three tests build a field from a box
  with no margin. They would get one more ring of sections.
- **The bounds of the work of a column in section coordinates.** The alignment commutes with the
  union, so the queue could hold one `FieldArea` for each column. `FieldArea` then needs `union`.
  The block union stays in `BoundingBox` for both domains, so this adds a function and removes
  none.
- **The core of an influence in section coordinates.** A block edit is a point, and the reach is
  15 blocks. A core of whole sections erases more than the edit needs.
- **The marking cost in whole sections.** It changes the plan of the most frequent edit. One
  block has bounds of 31 blocks on each side: 29791 cells. Its field has at most 27 sections:
  110592 cells. Today the plan is selective. The bounds touch the same 27 sections for most
  positions, so a cost in sections is equal to the field, and the plan erases everything. That is
  a change of behaviour, and it needs a bench.
- **A crate for `FieldArea`.** It has one domain as its user. RFD 14, determination 24, forbids a
  crate for a helper.
- **Options A, B and C of RFD 23.** That RFD gives the defect of each.

## Open questions

1. **Who counts the cells of the marking cost?** The count is the product of the three sides of
   `influence.bounds()`, in blocks. It is the only call of `BoundingBox::cells` that stays.
   - **Answer A.** The marking cost is a rule of the erase plan, as the Manhattan distance is the
     rule of reach. An influence has more than one count of cells: the cells in reach, and the
     cells of its bounds. The plan uses the second as an estimate. `Influence` computes it in a
     private function from the sides of its core, each with 30 added. `BoundingBox::cells` ends.
     The box reaches 7 functions after RFD 25.
   - **Answer B.** The count of the blocks of a box is a property of the box, and determination 2
     of RFD 23 keeps it. `BoundingBox::cells` stays with one caller. The box has 8 functions after
     RFD 25, and RFD 23 needs one more change.
   - The author proposes answer A and does not decide. Steps 2 and 3 are the same for both
     answers.

## What would reopen this

- A second crate needs the overlap or the cut of a box of sections. `SectionBox` then gets the
  function, and `FieldArea` holds a `SectionBox`.
- A caller gives the queue a box that can be inverted. `covering` and `section_aligned` then
  differ, and the step needs a test of that case.
- A bench of the light stage is slower after step 2 or step 3. Stop and report to the maintainer.
- RFD 25 keeps `moved`, `y_span` or `corners`. The count of 7 is then wrong.
- `deslop-please` reports a finding for the light engine after a step. Stop and report it.

## Objections

The review pass of RFD 1 has not run. A second agent that did not write this RFD reads it before
the coordinator makes the determination. The author records two objections of its own.

- **`FieldArea` is a second box of sections beside `SectionBox`.** It stands in part.
  `FieldLayout` already holds its own origin and sizes, so the count of representations does not
  grow. The first point of section "What would reopen this" gives the condition that joins the
  two types.
- **Answer A hides `cells` in the same way as the refused move of `middle_block_x`.** It stands
  until the ruling. The difference that the author sees: the caller does not ask for the cells
  of a box that it holds. It asks for an estimate of the cost of an influence, and the influence
  chooses the box.

## References

- RFD 1: Requests for Discussion. `docs/rfd/0001-requests-for-discussion.md`.
- RFD 14: The crate rule and the sub-group directories of a layer, determination 24.
  `docs/rfd/0014-crate-rule-and-layer-groups.md`.
- RFD 23: Narrow the interfaces of the core, numeric and voxel crates, determinations 2, 3 and
  12, section "The block box", ruling 2 and step 9.
  `docs/rfd/0023-core-numeric-voxel-interfaces.md`.
- RFD 25: the geometry of a piece in the structure crates. The sibling of this RFD.

## Status

2026-12-07: the author proposes this RFD. Determinations 1 to 8 keep each rule of RFD 23, and the
coordinator approved such a design in advance. The open question waits for the ruling of the
coordinator, so the state is discussion. Steps 2 and 3 do not depend on the answer. Step 4 does.
