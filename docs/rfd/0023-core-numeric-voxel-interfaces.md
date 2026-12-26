# RFD 23: Narrow the interfaces of the core, numeric and voxel crates

- Authors: andreypfau
- State: published
- Labels: crate, core, numeric, voxel

This RFD gives the design that closes the `shallow-module` findings of `mcrs_minecraft_core`,
`mcrs_minecraft_numeric` and `mcrs_voxel`. Each of the three crates is a vocabulary: it shows many
small functions and hides almost nothing. The design uses four tools and no lint exception. It
closes the findings of `mcrs_minecraft_numeric` and `mcrs_voxel`. It does not close the finding of
`mcrs_minecraft_core`: the type `BoundingBox` keeps 13 functions by each tool that the author can
defend, and the limit is 7. Determination 12 gives the options and needs a ruling. Read this RFD
before you add a function to one of the three crates, or move an item out of
`mcrs_minecraft_core`.

The author read the code on the branch `deslop-rfd-corenum` at commit `e6a251608`. The author read
the source of `deslop-please` 0.2.0, file `src/lint/shallow.rs`. A scratch copy of the lint printed
each full list of this RFD. No scratch copy of the workspace holds the design. Each number "after"
is arithmetic on the printed lists, not a measurement. No test ran.

## Problem

The baseline `.deslop-please.allow` holds these three lines:

```
shallow-module mcrs_minecraft_core
shallow-module mcrs_minecraft_numeric
shallow-module mcrs_voxel
```

- `mcrs_minecraft_core` holds seven different things: directions, a block box, positions, voxel
  shapes, serde helpers, the game version and four small wire values. 74 crates name it in a
  manifest. A crate that needs `is_default` builds the voxel shapes.
- `mcrs_minecraft_numeric` is a flat list of 29 public functions. A reader learns 25 names before
  the reader finds the one function that the reader needs.
- `mcrs_voxel` gives a column four functions for two positions. It also holds 267 lines that no
  crate uses.

A change on the branch `deslop-fix-shallow1` moved `ColumnPos::middle_block_x` and
`middle_block_z` into their one user crate as free functions. The coordinator refused it. The
middle block is a property of the column, so the move only hides the function from the lint. This
RFD does not use that move.

## What is known

Each count is a measurement at commit `e6a251608`.

### The check of the lint

- A module is shallow when three conditions are true together. It shows more than 7 functions.
  One of its lists is longer than 7. It hides no more functions than it shows.
- A list is the list of the things that the module shows, or the list of the shown functions of
  one thing.
- A function is shown when production code outside the crate calls it.
- A method is on the list of its type. A free function that names a type of its crate is on the
  list of that type. Thus `lerp<F: Float>` is on the list of `Float`. A free function that names
  no type of its crate is a thing of its own.
- The lint does not count a function of a trait `impl` block. It does not count a wrapper, which is
  a function that only forwards a call or returns a field.

The lint has three gaps. Each gap makes a count too small.

- It does not resolve a call in a chain. `mcrs_minecraft_light_engine` calls
  `area.inflated(1).section_aligned()`, and the lint lists `section_aligned` as hidden.
- It does not read a serde attribute. `default_true`, `is_true`, `flag` and `lenient` have 4 to 39
  user crates each, through `#[serde(default = "...")]`. The lint lists them as hidden.
- It does not count the four wrappers of `mcrs_voxel` and the four of `voxel_shape`.

This RFD gives two counts where they differ. The lint count decides the baseline line. The full
count adds each function that an outside crate calls in any way.

### The three crates today

| Crate | Shown | Hidden | Things | Lists above 7 |
|-|-|-|-|-|
| `mcrs_minecraft_core` | 61 | 45 | 24 | things 24, `BoundingBox` 15, `Direction` 11 |
| `mcrs_minecraft_numeric` | 26 | 7 | 25 | things 25 |
| `mcrs_voxel` | 23 | 17 | 5 | `ColumnPos` 8 |

The things of `mcrs_minecraft_core`, with the count of shown functions:

| Part | Things |
|-|-|
| orientation | `Direction` 11, `Mirror` 3, `DirectionSet` 2, `Rotation` 2, `Axis` 1, `CardinalLight` 1, `dist_manhattan` 1 |
| box and positions | `BoundingBox` 15, `RegionPos` 4, `QuartPos` 2, `block_pos_as_long` 1 |
| voxel shapes | `VoxelShape` 4, `ShapeRegistry` 3 |
| serde helpers | `BoundedString`, `HexRgb`, `unique_entries`, `optional_flag`, `compound_or_snbt`, `float_value`, `is_default`, `list_size`, `non_empty`, `unsigned_byte`, 1 each |
| version | `check_corpus_version` 1 |

The things of `mcrs_minecraft_numeric`: `Float` with `lerp` and `remap_clamped`, and 24 free
functions. `truncate_to_i32` has no caller outside the crate. `sine_table` and
`earlier_sine_table` have one: a test of `mcrs_minecraft_fixtures`.

The things of `mcrs_voxel`: `ColumnPos` 8, `LocalPos` 7, `BlockPos` 4, `BlockStateId` 2,
`SectionPos` 2. The 17 hidden functions are the methods of `VerticalWindow` and
`VerticalGridPolicy`. No file of `crates/`, `tools/`, `examples/` or `docs/` outside
`mcrs_voxel` names one of the two types.

### The users

`<inverse X>` is the command of RFD 14:
`cargo tree -i X -e normal --prefix none | cut -d' ' -f1 | sort -u`. Names in this RFD drop the
prefix `mcrs_minecraft_`.

| Item | User crates outside test code |
|-|-|
| `sin_nearest`, `cos_nearest` | `physics`, `command_coordinate`, `item_entity`, `vanilla_player_attack`, `loot_condition` |
| `sin_truncated`, `cos_truncated`, `sin_beta`, `cos_beta` | `worldgen_carver`, `worldgen_feature_place` |
| `wrap_degrees`, `atan2`, `radians_from_degrees` | `mob_control`, `entity_visual`, `physics`, `item_entity`, `environment`, `vanilla_player_attack`, `worldgen_feature_place` and three command crates |
| `wrap_degrees_f64` | `client_entity` |
| `inverse_sqrt_estimate` | `worldgen`, and `atan2` in the crate |
| `hsv_to_rgb` | `worldgen_builtin` |
| `lerp_i32` | `environment` |
| `ceil_to_i32` | `loot_condition`, one call |
| `floor_to_i32` | `worldgen_density` and `worldgen_surface`, one call each |
| `sign_f32`, `ln_f32` | `noise` (`interval.rs`) and `worldgen_density` (`density_node.rs`), one call each |
| `min_f32`, `max_f32`, `clamp_f32`, `pow_f32`, `floor_div`, `floor_mod` | 3 to 6 crates each |
| `lerp`, `remap`, `remap_clamped` | 2 to 9 crates each |
| `compound_or_snbt`, `unsigned_byte` | `item` |
| `list_size` | `block_transformer` |
| `block_pos_as_long` | `worldgen_structure_place` |
| `dist_manhattan` | `worldgen_feature_place` |
| `QuartPos` | `biome`, `worldgen_generator` |
| `RegionPos` | `anvil`, `region_disk`, `engine_host`, `client_gui`, `worldgen_preview` |
| `BoundingBox` | 13 crates: `light_engine`, `volume`, `simulation`, the world engine crates and the worldgen crates |

More facts:

- `x.floor() as i32` is in 81 lines of `crates/` outside tests. `floor_to_i32` has 2 callers.
- `worldgen_carver` holds a local enum `TrigIndex` that selects `sin_beta` or `sin_truncated`.
- `noise` holds a module `jmath` with `vmin`, `vmax`, `mul_add`, `lerp` and `sampler_lerp`.
  `worldgen_density` calls it in 24 places. The feature `fast` makes `jmath::lerp` one fused
  operation; without that feature it gives the bits of `numeric::lerp`. `vmin` differs from
  `min_f32` for zeros and NaN. This RFD does not change `jmath::lerp`; `numeric::lerp` is the
  exact one.
- `mcrs_minecraft_noise` shows 18 functions and hides 142.
- `Direction::relative` has 36 callers, all in `worldgen_structure`. `worldgen_feature_place` and
  `worldgen_generator` write `direction.normal() * n` in 9 places.
- `Rotation::rotate` calls `Direction::clockwise` for a quarter turn.
- The calls of `BoundingBox` come from two domains. The light engine calls `of_section` (9),
  `cells` (2), `distance_to` (1), `section_aligned` (1), `clamp_y` (1) and `corners` (1). The
  structure crates call `moved` (28), `center` (8), `y_span` (6), `from_corners` (4),
  `encapsulating` (1) and `corners` (1). Both call `union`, `intersects`, `contains`,
  `is_inside`, `inflated` and `point`.
- The lint lists `section_aligned` and `clamp_y` as hidden, because each call is in a chain. So
  17 functions of `BoundingBox` have a caller outside the crate, not 15.
- `light_engine/tests/it/batching.rs` calls `section_aligned` and `cells`.
- `Influence` of the light engine holds a box `core`. Its `contains` is
  `core.distance_to(pos) <= 15`. One caller asks it for each of the eight corners of a section.
- `crates/wire` holds 14 members. `crates/base/math` holds 5 crates.

### The witnesses

A script read the normal edges of `cargo metadata` and the paths `mcrs_minecraft_core::` in each
`src/`. The author then checked each witness of this RFD against `<inverse X>` of the user crates
of the other part.

| Part | Crates that use it and hold no user of the other part in their normal tree |
|-|-|
| serde helpers, without each other part of the core crate | `text`, `profile` |
| orientation, without serde helpers | `mesh`, `simulation` |
| orientation, without voxel shapes | `mesh`, `simulation`, `dimension`, `noise` |
| serde helpers, without voxel shapes | `text`, `profile`, `sound`, `biome` |
| trigonometry, without the other numeric functions | `physics`, `mob_control`, `command_coordinate`, `item_entity`, `worldgen_carver` |
| the other numeric functions, without trigonometry | `noise`, `enchantment`, `worldgen_density`, `worldgen_aquifer` |

## Determination

The maintainer delegated the design decisions of this work to the coordinator. Each point of this
section is proposed. The coordinator decides each point. Determination 12 holds an open choice.

1. **Four tools, in this order.** One: an item that one crate uses moves to that crate, when the
   item states a rule of that crate. Two: a set of functions that is one operation becomes one
   function with a parameter. Three: a function that restates the standard library or public data
   ends. Four: a part with a witness becomes a crate.
2. **The property test.** A function that states a property of its type stays a method of the
   type, with any number of user crates. Tool one never moves such a function. This is the
   reason of the refusal on the branch `deslop-fix-shallow1`.
3. **No trait `impl` replaces a named function to lower a count.** A new conversion `impl` counts
   as one shown function in the full count of this RFD.
4. **`mcrs_minecraft_numeric` becomes two crates.** `mcrs_minecraft_trig` holds the sine tables,
   the arctangent and the angle functions. `mcrs_minecraft_numeric` keeps the comparisons, the
   powers, the floor division and the interpolation. Neither depends on the other.
5. **The six sine functions become one type with two methods.** `Sine` is an enum with the
   variants `Nearest`, `Truncated` and `Beta`. `Sine::sin` and `Sine::cos` take radians as `f64`.
   `Beta` first narrows the argument to `f32`; that is exact for a value that came from an `f32`.
   The public enum `TrigIndex` of `worldgen_carver` ends, and `Sine` replaces it. Only the
   carver names it.
6. **Each numeric function with one user crate moves to that crate.** `hsv_to_rgb` moves to
   `worldgen_builtin`. `lerp_i32` moves to `environment`. They become private.
7. **`floor_to_i32`, `ceil_to_i32` and `truncate_to_i32` end.** Each is one cast of the language.
   A caller writes `x.floor() as i32`, as 81 lines do today.
8. **`sign_f32` and `ln_f32` move into `noise::jmath`.** They are the kernels of two density
   operations. Their two callers are the value path in `worldgen_density` and its interval twin in
   `noise`. `worldgen_density` already takes its other kernels from `jmath`.
9. **`remap` becomes generic over `Float`.** Its expression is the expression of `lerp` with the
   progress as factor, so each result keeps its bits.
10. **`mcrs_minecraft_core` loses three parts.** The serde helpers become
    `mcrs_minecraft_codec`. The voxel shapes become `mcrs_minecraft_voxel_shape`. The box and the
    positions go to the crates of point 11. The orientation types, the version and the four wire
    values stay. The crate keeps its name.
11. **Positions live with positions.** `RegionPos` and `BoundingBox` move to `mcrs_voxel`.
    `QuartPos` moves to `biome`. `block_pos_as_long` moves to `worldgen_structure_place`, and
    `dist_manhattan` moves to `worldgen_feature_place`.
12. **`BoundingBox` shows at most 7 functions before it moves. The author found no design that
    gives this and keeps points 2 and 3.** Section "The block box" gives the changes that the
    author defends, from 17 functions to 13, and the options for the other six. The coordinator
    rules. `BoundingBox` stays in `mcrs_minecraft_core` until then, and the core crate keeps its
    finding until then.
13. **`Direction` shows 7 functions.** `all()` becomes the constant `ALL`, beside `HORIZONTAL`. A
    caller of `clockwise()` calls `Rotation::Clockwise90.rotate(direction)`. A caller of
    `relative(pos, n)` writes `pos + direction.normal() * n`. These three leave 8. The eighth is
    `id()`: the enum declares its six discriminants, and `direction as usize` replaces the call.
    The author applies tool three here, because the number is declared data. Point 2 can also
    read `id` as a property. Open question 2 asks for the ruling.
14. **A column gives a position, not two coordinates.** `ColumnPos::min_block(y)` and
    `ColumnPos::middle_block(y)` return a `BlockPos`. They replace `min_block_x`, `min_block_z`,
    `middle_block_x` and `middle_block_z`. `SectionPos::min_block` has this shape today. About 6
    of the 16 calls read one coordinate alone. Each of them gives a `y` that it does not use.
15. **`VerticalWindow` and `VerticalGridPolicy` end.** No crate uses them. This point does not
    change a lint result of this RFD; the design passes with them and without them.
16. **The game version stays in `mcrs_minecraft_core`.** A version crate has witnesses
    (`network`, `datapack`), but the count does not need it. It is the first cut to make when the
    list of things of the core crate grows.

## Proposal

### The crates

| Crate | Path | Holds | Witness |
|-|-|-|-|
| `mcrs_minecraft_numeric` | `crates/base/math` | `Float`, `lerp`, `remap`, `remap_clamped`, `min_f32`, `max_f32`, `clamp_f32`, `pow_f32`, `floor_div`, `floor_mod` | `noise`, `enchantment` build with it and without `mcrs_minecraft_trig` |
| `mcrs_minecraft_trig` | `crates/base/math` | `Sine`, `atan2`, `inverse_sqrt_estimate`, `wrap_degrees`, `wrap_degrees_f64`, `radians_from_degrees`, the two tables | `physics`, `mob_control` build with it and without `mcrs_minecraft_numeric` |
| `mcrs_minecraft_core` | `crates/wire` | `Direction`, `Axis`, `DirectionSet`, `Rotation`, `Mirror`, `CardinalLight`, the version, `Baked`, `Look`, `LookAnchor`, `HeightmapName`, `BlockStateNumber` | Lower part of the shapes. `mesh` and `simulation` build with it, without the two new crates |
| `mcrs_minecraft_codec` | `crates/wire/core` | the content of `codec.rs`, and the wire `impl` blocks of its types | `text`, `profile` build with it and without `mcrs_minecraft_core` |
| `mcrs_minecraft_voxel_shape` | `crates/wire/core` | `VoxelShape`, `ShapeRegistry`, `Aabb`, the face masks | Upper part (RFD 14, determination 13). It depends on the core crate for `Direction` |
| `mcrs_voxel` | `crates/base/vocab` | today's positions, `RegionPos`, and `BoundingBox` after determination 12 | No cut. The users of the two types hold `mcrs_voxel` today |

**Superseded in part.** `BlockStateNumber` is in `mcrs_minecraft_wire`, behind the feature
`voxel`, and `mcrs_minecraft_core` does not hold it. The type is the number of a block state on
the wire, before a check against the registry. Its only behaviour is its codec, and the codecs
of the other `mcrs_voxel` types are in the same place. The move follows step 4 of the redesign
in [RFD 51](0051-crate-boundaries.md), section "A 16th entry".

- The numeric cut has two parts with no edge. One witness is enough (RFD 14, determination 14).
  Both sides have one.
- The core cut has three parts. Each pair has a witness (RFD 14, determination 15). Section
  "The witnesses" gives them. `sound` is not a witness against the core crate: `datapack` is in
  its tree and reads the version.
- `mcrs_minecraft_codec` has a dependency of its own: `mcrs_minecraft_nbt`. After the cut the
  core crate needs neither `mcrs_minecraft_nbt` nor `mcrs_minecraft_snbt`.
- `crates/wire/core` is the directory that RFD 14 gives to the core crate. The two new crates
  start there. `crates/wire` then holds 15 members. `crates/base/math` holds 6 crates.
- Each new crate starts as `#![no_std]` with `alloc` when its dependencies allow it. The files of
  the codec crate name `std::fmt`, `PhantomData` and `std::error::Error`, which `core` has. Step
  6 checks `mcrs_minecraft_nbt`, `mcrs_minecraft_resource` and `mcrs_minecraft_wire`. The files of
  the shape crate name no item of `std`.
- `mcrs_minecraft_trig` keeps `std::sync::LazyLock` for the two tables, as the numeric crate does
  today. A table of 65536 entries as a constant is a change of this crate that this RFD does not
  make. Its commit message gives this reason.
- Only `codec.rs` of the core crate names `mcrs_minecraft_nbt` and `mcrs_minecraft_snbt`. `wire.rs`
  names two codec types; those `impl` blocks move with the types. No other file of the core crate
  names an item of `codec.rs`, so the two parts have no edge.
- The lint counts 17 entries in `src/` of the core crate today. It counts 12 after step 7 and 11
  when `BoundingBox` moves.

### The numeric interface

| Today | After | Tool |
|-|-|-|
| `sin_nearest`, `cos_nearest`, `sin_truncated`, `cos_truncated`, `sin_beta`, `cos_beta` | `Sine::sin`, `Sine::cos` | two |
| `sine_table`, `earlier_sine_table`, `SINE_TABLE_LEN` | no change | a test of the fixtures crate reads them |
| `floor_to_i32`, `ceil_to_i32`, `truncate_to_i32` | the cast | three |
| `hsv_to_rgb`, `lerp_i32` | private in the user crate | one |
| `sign_f32`, `ln_f32` | `noise::jmath` | one |
| `remap` | generic over `Float` | two |

- `hsv_to_rgb` and `lerp_i32` are free functions that name no type. Each states a rule of its one
  user: the colour of a biome, and the interpolation of an integer attribute. The property test
  does not apply.
- `Sine::sin` and `Sine::cos` have `#[inline]`. Each caller except the carver gives a constant
  variant, so the compiler removes the `match`. The carver has that `match` today.
- `lerp`, `remap`, `remap_clamped`, `floor_div`, `floor_mod`, `min_f32`, `max_f32` and
  `clamp_f32` get `#[inline]` where they do not have it. No profile except `dist` has `lto`.
- The bit tests of the three sine paths, of `atan2` and of the comparisons move with their
  functions and keep their cases.

### The orientation types

`Direction` after determination 13: `axis`, `from_y_rot`, `is_positive`, `is_vertical`, `name`,
`normal`, `opposite`. Each is a property of a direction or the one constructor from a yaw.

- `clockwise` stays in the crate as `pub(crate)`. `Rotation::rotate` calls it.
- `relative` is `normal` and one multiplication. It is not a property.
- `id` restates the discriminant. The declaration `Down = 0` to `East = 5` is the data that the
  wire and each table of six read. With `id` kept, `Direction` shows 8 functions.
- `dist_manhattan` names no type of the crate and has one user crate.

### The block box

17 functions of `BoundingBox` have a caller outside the crate. Its fields `min` and `max` are
public. The author defends four changes.

| Function | After | Basis |
|-|-|-|
| `point(p)` | `from_corners(p, p)` | A point is a box. 5 calls |
| `encapsulating(p)` | `union(BoundingBox::from_corners(p, p))` | 1 call |
| `of_section(s)` | `SectionPos::blocks(self)` | A property of the section, beside `min_block`. It needs the box in `mcrs_voxel` |
| `distance_to(p)` | private in `Influence` of the light engine | A box has more than one distance. The Manhattan distance is the reach rule of light |

13 functions stay: `from_corners`, `moved`, `inflated`, `union`, `intersects`, `contains`,
`is_inside`, `center`, `corners`, `y_span`, `cells`, `section_aligned`, `clamp_y`. Each is a
property or an operation of a box, so determination 2 keeps it. The lint sees 11 of them. The
limit is 7.

One more change is possible in the light engine. `Influence` can answer whether it covers a box:
the Manhattan distance to the farthest corner is the sum of the largest distance on each axis. The
result is the same as the test of eight corners. `corners` then has one caller, and it stays shown.

The options for the other six functions:

| Option | Change | Named functions | Defect |
|-|-|-|-|
| A | `cells`, `section_aligned` and `clamp_y` become functions of the light engine. `y_span` and `corners` go to the structure crates. `is_inside(p)` becomes `contains(BoundingBox::from_corners(p, p))` at 24 calls | 7 | Five properties of the box move to a user crate. Determination 2 forbids it. The tests of the light engine that call `cells` and `section_aligned` change |
| B | `From<BlockPos>` replaces `point`, `from_corners` and `is_inside`. `box + delta` replaces `moved` | 9, and 2 new `impl` blocks | Determination 3 forbids it, and the count stays above 7 |
| C | `size() -> IVec3` replaces `y_span` and `cells` | 12 | It does not reach 7. The light engine then holds the saturating product |
| D | The two domains get a design of their own. The light engine holds its fields in section coordinates in a type of its own. The structure crates hold the geometry of a piece in a type of their own. `BoundingBox` keeps the six functions that both domains call, and `center` | 7 | Each design is an RFD and changes a rules crate. The finding of the core crate stays open until both merge |

- A cut of `BoundingBox` into two types in one crate has no boundary: the two domains share six
  functions.
- A crate that hides more than it shows passes the lint with a wide type inside. That does not
  make the type narrower, so the author does not propose it.
- The author does not choose. Option D keeps each rule of this RFD and has the largest cost.
  Option A has the smallest cost and breaks determination 2.

### The voxel interface

- `ColumnPos` shows `new`, `distance_squared`, `chebyshev_distance`, `square`, `min_block` and
  `middle_block`.
- A caller that needs one coordinate reads `.x` or `.z` of the result.
- `RegionPos` arrives with its four functions and no change.

### The serde helpers and the shapes

- `compound_or_snbt` and `unsigned_byte` move to `item`. `list_size` moves to
  `block_transformer`. Each has one user crate and names no type that another crate reads.
- The other items of `codec.rs` move to `mcrs_minecraft_codec` without a change. A user path
  changes from `mcrs_minecraft_core::codec::X` to `mcrs_minecraft_codec::X`, also in each serde
  attribute string. Section "Amendment 1" then changes the functions among these items.
- `Bounded` of `mcrs_minecraft_wire` keeps its re-export from the core crate, or each user names
  the wire crate. The step chooses the second: one path for one item.
- The voxel shapes move without a change.

### The estimates

| Crate | Shown | Hidden | Things | Longest list | Passes by | Full count |
|-|-|-|-|-|-|-|
| `mcrs_minecraft_numeric` | 9 | 0 | 7 | `Float` 3 | each list is 7 or less | the same |
| `mcrs_minecraft_trig` | 7 | 3 | 6 | `Sine` 2 | 7 shown | the same |
| `mcrs_minecraft_core`, without the box | 17 | about 17 | 7 | `Direction` 7 | each list is 7 or less | the same |
| `mcrs_minecraft_core`, with the box of today | 32 | about 17 | 8 | `BoundingBox` 15 | it fails | 34 shown; `BoundingBox` 17 |
| `mcrs_minecraft_codec` | 7 | 13 | 7 | 1 | 7 shown | about 17 shown, about 17 things: it fails |
| `mcrs_minecraft_voxel_shape` | 7 | 11 | 2 | `VoxelShape` 4 | 7 shown | 11 shown; `VoxelShape` 7 |
| `mcrs_voxel`, before the box | 25 | 17, or 0 after determination 15 | 6 | `LocalPos` 7 | each list is 7 or less | 27 shown; the same lists |
| `mcrs_voxel`, with a box of 7 | 33 | the same | 7 | `BoundingBox` 7 | each list is 7 or less | 35 shown; the same lists |
| `mcrs_minecraft_noise` | 20 | 142 | not measured | not measured | it hides more | not measured |

- The things of the core crate: `Direction` 7, `Mirror` 3, `DirectionSet` 2, `Rotation` 2,
  `Axis` 1, `CardinalLight` 1, and `Version` with `check_corpus_version`.
- The things of the numeric crate: `Float` with three functions, and six free functions.
- The codec row is the weak row. The lint passes it, but the lint does not see the serde
  attributes. Section "Amendment 1" gives the counts and the design that replace this row.
- The row of the core crate needs the ruling on `id`. With `id` kept, `Direction` shows 8 and the
  crate fails.
- `biome` shows 20 functions and hides 87 today. `QuartPos` adds 2 shown functions, because
  `worldgen_generator` calls them.
- Not measured: the lint result of each other crate that receives a function. Each such
  function becomes private there, so it adds to the hidden count.

### What a user gets

- `text` and `profile` build no direction, no shape and no version.
- `mesh` and `simulation` build no serde helper of the core crate.
- `physics` and `mob_control` build the tables and no interpolation. `noise` builds no table.
- A reader of the numeric crate learns 7 names, not 25.

## Migration

Each step is one pull request with one commit. Each step is a `refactor`: it changes no
behaviour. Each commit builds, passes `cargo nextest run` for the crates that it touches, and
passes `cargo run -p xtask -- commit`. A step that touches `mesh`, `model` or a client crate needs
a run of the skill `run-client`.

1. **This RFD.**
2. **Numeric, the owners.** Move `hsv_to_rgb`, `lerp_i32`, `sign_f32` and `ln_f32`. Remove the
   three casts. Make `remap` generic.
3. **Numeric, the trigonometry crate.** Add `mcrs_minecraft_trig` with `Sine`. Change each call
   site. Remove `TrigIndex`. `.deslop-please.allow` loses `shallow-module mcrs_minecraft_numeric`.
4. **Voxel.** Add `ColumnPos::min_block` and `middle_block`, and change the 16 call sites. Remove
   `VerticalWindow` and `VerticalGridPolicy`. The baseline loses `shallow-module mcrs_voxel`.
5. **Core, the positions.** Move `RegionPos`, `QuartPos`, `block_pos_as_long` and
   `dist_manhattan`.
6. **Core, the codec crate.** Add `mcrs_minecraft_codec`. Move the three functions with one user.
   Change each path and each serde attribute string.
7. **Core, the shape crate.** Add `mcrs_minecraft_voxel_shape`.
8. **Core, the direction.** Apply determination 13, with the ruling on `id`.
9. **The block box.** This step waits for the ruling of determination 12. Apply the four changes
   of section "The block box" and the option that the coordinator chooses. Move `BoundingBox` to
   `mcrs_voxel` when it shows 7 functions or less. The baseline then loses
   `shallow-module mcrs_minecraft_core`.

Steps 2 to 3, step 4 and steps 5 to 9 are three migrations. They can run in parallel, except
that step 9 comes after step 4. `AGENTS.md` allows three open migrations.

The check of the last step:

- `deslop-please <crate>` reports "ok" for each of the six crates of section "The crates";
- `<inverse mcrs_minecraft_core>` does not hold `mcrs_minecraft_text`, and
  `<inverse mcrs_minecraft_codec>` does not hold `mcrs_minecraft_mesh`;
- `<inverse mcrs_minecraft_trig>` does not hold `mcrs_minecraft_noise`, and
  `<inverse mcrs_minecraft_numeric>` does not hold `mcrs_minecraft_physics`;
- `cargo run -p xtask -- crate-map` writes the three new crates into `docs/crates.md`;
- `cargo nextest run --workspace` passes.

**Expected changes of the baseline.**

- `grep -c '^shallow-module' .deslop-please.allow` gives 10 at this commit. It gives 9 after
  step 3 and 8 after step 4. These two removals need no ruling.
- The line of `mcrs_minecraft_core` goes after step 9. It needs the rulings of open question 2.
  Steps 5 to 8 lower the things of the crate from 24 to 8 and do not remove the line.
- The line `wide-directory crates/wire/mcrs_minecraft_core/src/` goes in step 5, when the lint
  counts 14 entries in `src/`. `grep -c '^wide-directory'` goes from 63 to 62.
- The baseline gets no new line. No step adds an `allow` entry or an `#[expect]`.
- A step stops when `deslop-please` reports a new finding for a crate that receives an item.

## Options not chosen

- **Unit structs as name spaces** (`Angle::wrap`, `Interpolation::lerp`). Such a type holds no
  value. It only moves a function to a list that the lint counts in another way.
- **A value type for degrees.** Each caller holds a yaw as `f32` in a component or a packet. A
  wrapper adds a conversion at each call site and hides nothing.
- **`min`, `max`, `clamp` and `sign` generic over `Float`.** No caller needs them for `f64`. The
  trait then needs `is_nan` and the sign test, which are new `impl` functions.
- **One numeric crate.** It shows 13 things after each move of this RFD.
- **A crate for `floor_div` and `floor_mod`, or for the three interpolation functions.** RFD 14,
  determination 24, forbids a crate for a helper.
- **`sign_f32` and `ln_f32` stay.** The numeric crate then shows 9 things.
- **A table type `[T; 6]` indexed by `Direction`.** The callers index arrays of their own; the
  discriminant already answers them.
- **`is_vertical` as a question to `Axis`.** It is a property of the direction, and determination
  2 keeps it.
- **`RegionPos` in `anvil`.** `client_gui` uses it and holds no `anvil` in its normal tree.
- **`BoundingBox` in a crate that hides more than it shows.** The lint then passes, and the type
  stays as wide as it is.
- **Wrappers for `point`, `encapsulating` and `is_inside`.** The lint does not count a wrapper.
  The full count does.
- **Private table getters in the trigonometry crate.** A test of the fixtures crate reads the two
  tables.
- **A version crate now.** Determination 16.
- **A rename of the core crate.** 74 manifests name it, and no count needs it.

## Rulings

The coordinator gives these rulings on 2026-12-07.

1. **The serde helpers.** Replaced. This ruling let the lint count decide, and the lint does not
   read a serde attribute string. Section "Amendment 1" replaces it.
2. **The block box.** Option D applies. Determination 2 does not give way. The light engine and
   the structure crates each get an RFD for a geometry type of their own. Step 9 waits for both.
   `Direction::id` becomes `direction as usize` over declared discriminants. Tool three applies.
3. **`mcrs_minecraft_noise` as the home of `sign` and `ln`.** Accepted. The lower user of a
   chain is the owner.
4. **The result of `ColumnPos::min_block`.** A `BlockPos`. The caller gives the `y`. An `IVec2`
   whose `y` is the z coordinate is not accepted.

## Amendment 1: the codec crate holds value shapes

This amendment replaces ruling 1. It is published. The maintainer gives the rulings of section
"Rulings of the amendment" on 2026-12-07.

The author read the code at commit `5b6acec9d`. Step 6 is in that commit, so
`mcrs_minecraft_codec` exists. `deslop-please` 0.2.0 reports no finding for the crate, and it
prints no count for a crate that passes. Each count "today" of this section is a count of `rg`.
The search read `src/` of each crate of `crates/`, `examples/` and `tools/`. It did not read
`tests/` and `benches/`. Each count "after" is arithmetic. No test ran.

### Why ruling 1 does not hold

Ruling 1 lets the lint count decide. The crate passes only because the lint does not read a
serde attribute string. With the attribute strings read, the crate shows 15 of its 21 named
functions, as 15 things. It fails each of the three conditions.

The crate holds two kinds of item today. One kind is a type with a `Serialize` and a
`Deserialize` implementation: `Bounded`, `BoundedString`, `HexRgb`, `RgbInt`, `ArgbInt`,
`IntArray`, `CompactList`. The other kind is a function that a serde attribute names. `AGENTS.md`
says that a shape is a `Serialize` or `Deserialize` implementation. The second kind breaks that
rule.

The call sites show the same defect:

- `text` declares two local types, `Flag` and `Siblings`. Each has one `Deserialize`
  implementation whose body is one call, to `optional_flag` and to `non_empty`.
- The module `compact_list` gives the reading of `CompactList<T>` a second time, for one field of
  `environment`.
- `flag` has no caller. `mcrs_minecraft_nbt::nbt_flag` gives the same reading, at 51 fields in 5
  crates.
- `long_value` has no caller. `float_value` is `f32::deserialize`.
- 14 fields in 5 crates write `skip_serializing_if = "Clone::clone"` where 9 other fields write
  `is_true`.

### The abstraction

The crate names one abstraction: a value shape. A value shape is a value type whose `Serialize`
and `Deserialize` implementations are the rule of the game for one primitive of a data file. The
primitives are a number, a string, a colour and a list.

Three rules follow.

- **A shape is a type.** The attributes `with`, `deserialize_with` and `serialize_with` name a
  shape. No function of the codec crate is the target of one of these attributes. A field that
  needs a shape has the type of that shape.
- **A reader that code calls is a function.** A `Deserialize` implementation of a domain type
  can call a shared reader. The lint counts that call today. `int_value` and `unique_entries`
  are such readers.
- **Presence is not a shape.** The attributes `default` and `skip_serializing_if` say whether a
  key is in the file. Serde decides that in the container, and a value cannot omit its own key.
  So each of these attributes needs the path of a function. The crate keeps the smallest set:
  `is_default`, `default_true` and `is_true`. This is the only use of a codec function in an
  attribute string.

A shape type keeps a public field, as `Bounded(pub i32)` and `HexRgb(pub u32)` do today. A caller
reads the value with `.0`. This amendment adds no `Deref` and no conversion implementation.

### The shape of each helper

| Item today | The value that it describes | After | Home |
|-|-|-|-|
| `int_value` | An `i32` that the file can give as any number | The alias `Int` for `Bounded<{ i32::MIN }, { i32::MAX }>` at each field. The function stays for the 7 calls in code | codec |
| `long_value` | No caller | Deleted | none |
| `float_value` | An `f32`. It restates `f32::deserialize` | Deleted. Tool three | none |
| `Number` | A number that a visitor gives back to a reader | No change | codec |
| `non_empty` | A list with one entry or more | The type `NonEmpty<T>(pub Vec<T>)` | codec |
| `unique_entries` | A map that keeps its order and refuses a second equal key | No change. No attribute names it. Each of its 3 callers is the `Deserialize` implementation of a domain type | codec |
| `compact_list::serialize`, `compact_list::deserialize` | A list that the file can give as one entry | Deleted. The field has the type `CompactList<T>` | codec |
| `lenient` | A value that is its default when the file gives a wrong one | The type `Lenient<T>(pub T)` | codec |
| `lenient_float` | The range of a sound. A value that is not a number is no range | The type `SoundRange(pub Option<f32>)` with its own `Deserialize` implementation | `sound` |
| `CompactList::is_empty` | A presence test. One attribute names it | Deleted. The attribute names `is_default` | none |
| `flag` | A boolean that NBT holds as a byte. No caller | Deleted. `nbt_flag` gives the same reading | none |
| `optional_flag` | The same boolean, in a field that can be absent | It moves, without a change, beside `nbt_flag` | `nbt` |
| `is_default` | No value. A key is absent when its value is the default | No change | codec |
| `default_true`, `is_true` | No value. A key is absent when its boolean is true | No change. The 14 fields with `Clone::clone` name `is_true` | codec |
| `argb_from_floats` | A colour from four channels. No caller outside the crate | `pub(crate)` | codec |
| `Validate`, `validated!` | A type that checks itself after it is read | No change | codec |

- `Int` adds no implementation. `Bounded` reads through `int_value` today, and a range of the
  full `i32` refuses no value. Each container of the 10 fields derives only `Serialize` and
  `Deserialize` from the traits of the project. `Bounded` has no `Encode` and no `Decode`. A
  wire implementation that a person wrote reads `.0`.
- `Lenient<T>` keeps the dependency on `mcrs_minecraft_nbt`, which `IntArray` also needs. Each of
  its 5 fields is in a private struct that derives only `Deserialize`.
- `NonEmpty<T>` checks the list when it reads it. It writes the list without a check, as the
  field does today. A check at the write is a change of behaviour, and this amendment does not
  make it.
- `NonEmpty<T>` needs each trait that its containers need. 15 of the 18 fields are in an enum
  with the attribute `registry_value`. So the type needs `Resolve`, as `CompactList<T>` has it.
  Step 13 stops and reports if the containers need a trait that the codec crate cannot name.
- `SoundRange` is a type of `sound`, because one crate uses that rule. It is not a free function
  in a user crate. Its container derives `Encode` and `Decode`, so the type needs both, with
  the wire form of `Option<f32>`. The field names `is_default` in place of `Option::is_none`.
- `optional_flag` and `nbt_flag` are one reading: a boolean, or a number that is not zero. The
  crate that owns the byte owns both. The move does not make `optional_flag` a shape. This
  amendment adds no type `Flag`, because `nbt_flag` would stay beside it at 51 fields as a second
  model. Ruling 3 of the amendment gives the type to a later RFD.
- `CompactList<T>` has `Default` and `PartialEq`, so `is_default` gives the result of
  `is_empty`.
- `save` holds a local `default_true` for 2 fields. Its normal tree does not hold the codec
  crate. This amendment does not change `save`.
- A boolean that is `true` when absent keeps `default_true` and `is_true`. Ruling 2 of the
  amendment refuses a type with a default of `true`. Such a type only holds a `Default`
  implementation, so it is `default_true` in another form.

### The cost at the call sites

| Change | Fields | Other sites | Crates |
|-|-|-|-|
| `i32` to `Int` | 10 | none | `item`, `environment`, `particle` |
| `float_value` deleted | 4 attributes end | 4 calls become `f32::deserialize(d)` | `particle`, `item` |
| `Vec<T>` to `NonEmpty<T>` | 18 | The local type `Siblings` of `text` ends | `worldgen_feature`, `block_predicate`, `worldgen_structure`, `item`, `loot_condition`, `text` |
| `Vec<T>` to `CompactList<T>` | 1 | none | `environment` |
| `T` to `Lenient<T>` | 5 | none. 4 of the 5 are in private structs of `text` | `text`, `item` |
| `Option<f32>` to `SoundRange` | 1 | readers of `SoundEventValue::range` | `sound` |
| `optional_flag` moves to `nbt` | 0 | 6 attributes and 1 call keep the name. 2 `use` lines change | `text`, `item` |
| `CompactList::is_empty` to `is_default` | 0 | 1 attribute | `item` |
| `Clone::clone` to `is_true` | 14 attributes | none | `item`, `model`, `protocol_game`, `text`, `worldgen_feature` |

- A reader of a field that changes its type adds `.0`. The author did not count these readers.
- `loot_condition` holds a local `non_empty` for a list of `f32`. The step of `NonEmpty`
  replaces it when the two readings give the same error.
- No field of `Style` changes in this amendment.

### The counts

The crate has 21 named functions today and 11 after. The 11 are `is_default`, `default_true`,
`is_true`, `int_value`, `unique_entries`, `HexRgb::of`, `BoundedString::check`,
`BoundedString::new`, `Bounded::new`, the private text of the range error and
`argb_from_floats`.

| Count | Today | After |
|-|-|-|
| The lint of today: calls in code | 8 shown, 13 hidden. It passes, because it hides more | 5 shown, 6 hidden. It passes |
| The lint with the attribute strings read | 15 shown, 6 hidden, 15 things. It fails | 7 shown, 4 hidden, 7 things. It passes at the limit |
| The full count, with ruling 1 of the amendment | the same 15 | 7 shown, 4 hidden, 7 things. It passes at the limit |

- The 8 of the first row: `optional_flag`, `float_value`, `int_value`, `non_empty`,
  `unique_entries`, `is_default`, `HexRgb::of` and `BoundedString::check`. Section "The
  estimates" gives 7. The eighth is `is_default`: the public module `harness` of `item` calls it.
- The second row adds `default_true` (31 fields in 7 crates), `is_true`, `lenient`,
  `lenient_float`, the two functions of `compact_list` and `CompactList::is_empty`. The
  attributes name `is_default` at 137 fields in 15 crates.
- The 7 after: `is_default`, `default_true`, `is_true`, `int_value`, `unique_entries`,
  `HexRgb::of` and `BoundedString::check`. Each free function is a thing of its own, so the
  list of things is also 7.
- The second row has no margin. One more function fails it. The lint does not count
  `Validate::validate`, which is a method of a trait; 10 crates call it through `validated!`.
  With that method the row is 8, and it fails.
- The third row counts no trait implementation of a shape type. Ruling 1 of the amendment makes
  the implementations of `NonEmpty`, `Lenient` and `SoundRange` properties of their types. With
  determination 3 read strictly, the row is 9 and it fails.
- The names that a reader learns go from 15 functions to 7 functions and 3 new types. The crate
  does not become much narrower. It becomes one kind of thing, and each count of it is true.
- `src/` holds 15 entries today and 13 after: `bounded.rs`, `bounded_string.rs`, `color_int.rs`,
  `compact_list.rs`, `default_value.rs`, `hex_rgb.rs`, `int_array.rs`, `java_integer.rs`,
  `lenient.rs`, `lib.rs`, `non_empty.rs`, `unique_entries.rs` and `validate.rs`.
- Not measured: the lint result of `mcrs_minecraft_nbt` and of `sound` after their step.

### The crate stays

`mcrs_minecraft_codec` stays, with its name and its path. 65 crates hold it in their normal
tree. Its items have 2 to 15 user crates each, so no one user crate can own them. A crate for
the three presence functions alone is a crate for a helper, and RFD 14, determination 24,
forbids it.

A new item of the crate is a type. A pull request that adds a function for a `with`,
`deserialize_with` or `serialize_with` attribute to the crate breaks this amendment. A new
presence function for `default` or `skip_serializing_if` needs an RFD.

### Migration of the amendment

Each step is one pull request with one commit, and each is a `refactor`. The conditions of
section "Migration" apply. The steps continue the migration of steps 5 to 9; they do not open a
new one. Steps 12 to 15 need step 11 and do not need each other.

10. **This amendment.**
11. **The items without a user, and the second ways.** Delete `flag`, `long_value`, `float_value`
    and the module `compact_list`. Rename `compact_list_type.rs` to `compact_list.rs`. Make
    `argb_from_floats` `pub(crate)`. Change the field of `environment` to `CompactList<T>`.
    Change the attribute of `CompactList::is_empty` to `is_default`, and delete the function.
    Change the 14 `Clone::clone` attributes to `is_true`. Delete the local `default_true` of
    `save`.
12. **`Int`.** Add the alias. Change the 10 fields.
13. **`NonEmpty`.** Add the type. Change the 18 fields. Remove `Siblings` of `text`. Delete
    `non_empty`.
14. **`Lenient` and `SoundRange`.** Add the two types. Change the 6 fields. Delete `lenient` and
    `lenient_float`.
15. **The flag reader.** Move `optional_flag` to `mcrs_minecraft_nbt`. Change the 2 `use` lines.

The checks:

- Each step keeps each test of the crates that it touches, with no change to an expected value.
- Step 14 keeps the test of the sound range. That test reads each NBT number, and it reads no
  JSON value that is not a number.
- After step 15, `lib.rs` of the codec crate exports five functions: `is_default`,
  `default_true`, `is_true`, `int_value` and `unique_entries`.
- After step 15, `rg '(deserialize_with|serialize_with|with) = "' crates` gives no line that
  names an item of `mcrs_minecraft_codec`.
- A step stops when `deslop-please` reports a new finding. Do not add an allow line.

### Options not chosen in the amendment

- **Ruling 1.** It keeps the functions because the lint does not see them.
- **One generic adapter, `via::<Shape, _>`, for each `deserialize_with`.** The field keeps its
  plain type. The function still lives in an attribute string, and each field names two things.
- **A unit struct for each reading** (`As::<JavaInt>`). Such a type holds no value. Section
  "Options not chosen" refuses it for the numeric crate.
- **A method in place of each function** (`Int::read`, `NonEmpty::read`). The attribute string
  then names a method. Nothing else changes.
- **A type for `unique_entries` and for the 7 calls of `int_value`.** A caller then writes
  `UniqueEntries::deserialize(d)?.0`. The type is a name space there, and the call is no
  shorter. A field of that type needs `Resolve` and the wire traits of its container.
- **A type `Flag` in `mcrs_minecraft_nbt` in this amendment.** `nbt_flag` stays at 51 fields, so
  the type is a second model, and no pull request of this amendment deletes the first.
- **Each function moves to its largest user crate.** Each has 2 to 15 user crates. Determination
  2 and the refusal on the branch `deslop-fix-shallow1` forbid the move.
- **A colour crate for `HexRgb`, `RgbInt` and `ArgbInt`.** The author measured no witness. No
  count of the second row needs the cut.
- **`Lenient<Option<f32>>` for the sound range.** `Lenient` reads through an NBT tag, and a JSON
  boolean becomes a byte there. The range gives no value for a boolean.
- **A private field and a checked constructor for `NonEmpty`.** It is the stronger type. It adds
  a constructor and a reader to the shown functions, and each site that builds a list changes.
  The types of the crate keep a public field today.
- **`Option<T>` in place of `is_default`.** The field then holds "absent" and not the default.
  Each of 137 readers must give the default.

### Rulings of the amendment

The maintainer gives these rulings on 2026-12-07 and accepts the design.

1. **The trait implementations of a shape type.** `Serialize`, `Deserialize`, `Encode` and
   `Decode` of a shape type are properties of the type. They are not separate shown functions.
   The shown item is the type. Determination 3 applies to a conversion that replaces a named
   function, not to a shape type.
2. **A boolean that is `true` when absent.** `default_true`, `is_true` and `is_default` stay
   functions. Serde accepts only the path of a function for `default` and
   `skip_serializing_if`. This is the only allowed use of a codec function in an attribute
   string. It is for presence only. No `with`, `deserialize_with` or `serialize_with` attribute
   names a codec function.
3. **The flag of NBT as a type.** Out of scope. A type `Flag` in `mcrs_minecraft_nbt` that
   replaces `nbt_flag` and `optional_flag` needs a later RFD. That RFD also decides whether a
   JSON number is a valid boolean. `nbt_flag` reads a number as a boolean from JSON today. The
   change touches 51 fields of `nbt_flag` and 6 fields of `optional_flag`, in 5 crates.

## What would reopen this

- A list that sits at the limit gets one more entry. These values are exactly 7: the things of
  `mcrs_minecraft_numeric`, of `mcrs_minecraft_core` and of `mcrs_voxel` with the box; the shown
  functions of `mcrs_minecraft_trig` and `mcrs_minecraft_voxel_shape`; the lists of `Direction`,
  `LocalPos` and `BoundingBox`. After amendment 1 the codec crate shows exactly 7 functions with
  the attribute strings read.
- The codec crate gets a function that a `with`, `deserialize_with` or `serialize_with`
  attribute names. Amendment 1 forbids it.
- For the core crate, the next cut is the version crate. For `mcrs_voxel`, the next cut has no
  witness today, so a new position type needs a design first.
- A new version of the lint resolves a chained call, reads a serde attribute or counts a wrapper.
  The full counts of section "The estimates" then become the lint counts.
- A second crate needs `hsv_to_rgb`, `lerp_i32`, `block_pos_as_long` or `dist_manhattan`. The
  function then returns to a shared crate.
- A bench of the carver, of `physics` or of the density evaluator is slower after step 2 or 3
  with the `#[inline]` attributes in place. Stop and report to the maintainer.
- `deslop-please` reports a finding after a step. Stop and report it. Do not add an allow line.

## Objections

The review pass of RFD 1 has not run. A second agent that did not write this RFD reads it before
the coordinator makes the determination. Its objections go here.

## References

- RFD 1: Requests for Discussion. `docs/rfd/0001-requests-for-discussion.md`.
- RFD 14: The crate rule and the sub-group directories of a layer, determinations 8, 13 to 16, 24
  and 25, and the row `crates/wire/core` of its table.
  `docs/rfd/0014-crate-rule-and-layer-groups.md`.
- RFD 22: Cut the Molang crate. It gives the form of the witness tables.
- `.deslop-please.allow`: the baseline.
- `AGENTS.md`, section "Version": it names `mcrs_minecraft_core::VERSION`. This RFD keeps that
  path.

## Status

2026-12-07: the author proposes this RFD. Determinations 1 to 16 are proposed. The same day the
coordinator gives the rulings of section "Rulings" and publishes the RFD. Steps 2 to 8 can start.
Step 9 waits for the two RFDs of ruling 2.

2026-12-07, amendment 1: the maintainer asks for a design that replaces ruling 1. The author
proposes section "Amendment 1". Steps 13 and 14 wait for the ruling of its open question 1. In
step 11, only the change of the `Clone::clone` attributes waits, for open question 2. Steps 12
and 15 and the other parts of step 11 can start. Open question 3 blocks no step.

2026-12-07, amendment 1: the maintainer accepts the design and gives the rulings of section
"Rulings of the amendment". The open questions of the amendment end. Amendment 1 is published.
Steps 11 to 15 can start.
