# Smooth light of block faces: behavioural specification

| Field | Value |
|-------|-------|
| Version | see `assets/minecraft/version.json` |

The client draws each face of a block in the chunk mesh with a shade and a light at each vertex.
The shade makes corners and edges darker where blocks touch. The light comes from the block
light and the sky light of the cells around the face. This document states how the client
computes these values for each vertex of a face.

## 0. Conventions

### 0.1 Terms

- **Block space**: the space of one block. The unit is the block. The block fills `[0, 1]` on
  each axis. +X is east, +Y is up and +Z is south.
- **Cell**: one block position of the world. A cell is found by its offset from the cell of the
  drawn block. The **own cell** is the cell of the drawn block, offset `(0, 0, 0)`.
- **Own state**: the block state in the own cell.
- **Direction**: one of `down` `(0, −1, 0)`, `up` `(0, 1, 0)`, `north` `(0, 0, −1)`, `south`
  `(0, 0, 1)`, `west` `(−1, 0, 0)` and `east` `(1, 0, 0)`. The vector of a direction is its
  offset in cells. `d + e` is the sum of the offsets.
- **Quad**: a face of the block model of the own state, after baking. A quad has four vertex
  positions in block space, in an order, and a direction `n`.
- **Cull face**: the direction that the block model gives to a quad, when a neighbour can hide
  the quad. A quad can have no cull face.
- **Shade override**: the direction in the field `shade_direction_override` of the element of a
  quad in the block model. The face shade then uses this direction in place of `n`.
- **Element emission**: the value of the field `light_emission` of the element of a quad in the
  block model, `0` to `15`. The default is `0`.
- **Normal axis**: the axis of `n`. The two other axes are the **in-plane axes**.
- **Bounding box**: the minimum `min` and the maximum `max` of the four vertex positions of a
  quad, on each axis.
- **Light level**: an integer from `0` to `15`. Each cell has a block light level and a sky
  light level.
- **Light value**: an integer from `0` to `240`, in sixteenths of a light level. A light value
  of a vertex is one value for block light and one value for sky light.
- **Occlusion shade**: the number `0.2` or `1.0` that a block state has. BSL-IN-002 states it.
- **Solid render**: the block state has an occlusion shape that fills the block. The block
  definition gives it.
- **Light dampening**: the number of light levels that a block state removes from light that
  goes through it, `0` to `15`. The block definition gives it.
- **Full collision**: the collision shape of the block state fills the block.
- **Emissive state**: a block state that the client always draws at full brightness. The block
  definition gives it as `mcrs:emissive_rendering`.
- **State emission**: the light emission of a block state, `0` to `15`. The block definition
  gives it as `minecraft:light_emission`.
- **Open cell**: a cell whose state is not solid render, or has a light dampening of `0`.
- **Smooth light**: the option of the client that turns on the smooth path of section 4. The
  default is on.
- **Golden artefact**: the file
  `crates/render/mesh/mcrs_minecraft_mesh_block/tests/fixtures/vanilla/block_smooth_light.json`. The task
  `dumpBlockSmoothLight` of `tools/vanilla-oracle` writes it.
- **Shade artefact**: the file
  `crates/render/mesh/mcrs_minecraft_mesh_block/tests/fixtures/vanilla/block_occlusion_shade.json`. The task
  `dumpBlockOcclusionShade` of `tools/vanilla-oracle` writes it.
- **Tint colour**: the colour that the client computes for the tint index of a face, per face.
  The tint colour has no effect on the shade byte.
- **Lightmap**: the image of 16 by 16 texels that the client builds each frame from the light
  levels and the environment. The horizontal axis is the block light level and the vertical
  axis is the sky light level.
- **f32**: an IEEE 754 single-precision number. Each operation rounds to the nearest f32.

### 0.2 Provenance and confidence

The labels of `registry.md`, section 0.3, apply. The kinds of rule are those of `README.md`,
section "Semantics, not accidents".

### 0.3 ID prefixes

| Prefix | Subject |
|--------|---------|
| `BSL-IN` | data of a cell |
| `BSL-FACE` | geometry of a quad |
| `BSL-MODE` | the choice between the smooth path and the flat path |
| `BSL-SMOOTH` | the smooth path |
| `BSL-FLAT` | the flat path |
| `BSL-OUT` | the values of a vertex, their interpolation and the pixel colour |

## 1. Data of a cell

### BSL-IN-001: Data that the client reads for each cell

- **Inputs:** a cell.
- **Behavior:** the client reads these values for the cell:
  1. the block state, with its occlusion shade, solid render, light dampening, full collision,
     emissive state and state emission;
  2. the block light level and the sky light level of the cell.
- **Postconditions:** the paths of sections 4 and 5 read only these values. They read no cell
  with an offset outside `[−2, 2]` on any axis.

Provenance: `source_suggested_black_box_confirmed` (golden artefact). Kind: client agreement.
Confidence: high.

### BSL-IN-002: Occlusion shade of a block state

- **Inputs:** a block state.
- **Behavior:**
  1. When the shade artefact lists the state in `exceptions`, the occlusion shade is the value
     `occlusion_shade` of that entry.
  2. Else, the occlusion shade is `0.2` when the state has full collision, and `1.0` when it
     does not.
- **Postconditions:** glass, stained glass, tinted glass, barriers and copper grates have the
  occlusion shade `1.0`. Mud, soul sand and snow with `layers=8` have the occlusion shade
  `0.2`.

The client must have the occlusion shade of each state at run time. The shade artefact is the
evidence. The block definition of a state carries the value in the component
`mcrs:occlusion_shade`, only when the value differs from item 2. The task `dumpDefinitions` of
`tools/vanilla-oracle` writes this component.

The occlusion shade has only the two values `0.2` and `1.0`. Another value of
`mcrs:occlusion_shade` is a content error of the block definition. This is a `design` choice:
the reference has no other value, and a flag is smaller than a number in the state data.

Provenance: `source_suggested_black_box_confirmed` (shade artefact). Kind: client agreement.
Confidence: high.

### BSL-IN-003: Light of a cell under a state

- **Inputs:** a cell `c`, and a block state `s`. The state `s` is not always the state of `c`.
  Each rule names `s`.
- **Behavior:**
  1. When `s` is an emissive state, the block light level is `15` and the sky light level is
     `15`.
  2. Else, the block light level is the maximum of the block light level of `c` and the state
     emission of `s`. The sky light level is the sky light level of `c`.
- **Postconditions:** the result is the **light of `c` under `s`**, two light levels.

Provenance: `source_suggested_black_box_confirmed` (golden artefact). Kind: client agreement.
Confidence: high.

---

## 2. Geometry of a quad

### BSL-FACE-001: Vertex corners

- **Inputs:** a quad with the direction `n`.
- **Behavior:** each vertex index of a quad has a corner. A corner is the side, minimum or
  maximum, on each in-plane axis:

  | `n` | vertex 0 | vertex 1 | vertex 2 | vertex 3 |
  |-----|----------|----------|----------|----------|
  | `down` | min x, max z | min x, min z | max x, min z | max x, max z |
  | `up` | min x, min z | min x, max z | max x, max z | max x, min z |
  | `north` | max x, max y | max x, min y | min x, min y | min x, max y |
  | `south` | min x, max y | min x, min y | max x, min y | max x, max y |
  | `west` | max y, min z | min y, min z | min y, max z | max y, max z |
  | `east` | max y, max z | min y, max z | min y, min z | max y, min z |

- **Postconditions:** a quad of a box face has its vertices at these corners of the box, in
  this order. The order is counter-clockwise, seen from the side that `n` points to. A rotated
  quad keeps the corners of its vertex indices. Sections 4 and 5 use the corner of the vertex
  index, not the position of the vertex.

Provenance: `source_suggested_black_box_confirmed` (golden artefact, field `positions`). Kind:
client agreement. Confidence: high.

### BSL-FACE-002: A quad on the boundary and a partial quad

- **Inputs:** the bounding box of a quad, its direction `n`, and the own state.
- **Behavior:**
  1. The quad is **planar** when `min` and `max` are equal on the normal axis.
  2. The quad is **flush** when one of these is true:
     - `n` points to the positive side of its axis, and `max` on that axis is more than
       `0.9999`;
     - `n` points to the negative side of its axis, and `min` on that axis is less than
       `0.0001`.
  3. The quad is **on the boundary** when it is planar, and it is flush or the own state has
     full collision.
  4. The quad is **partial** when, on one or more in-plane axes, `min` is `0.0001` or more, or
     `max` is `0.9999` or less.
- **Postconditions:** a quad on the boundary takes its light from the cell in front of it. A
  planar quad inside a block with full collision is on the boundary. The comparisons use f32.

Provenance: `source_suggested_black_box_confirmed` (golden artefact, cases `inset_in_full_block`,
`post`, `thin_layer`, `diagonal`). Kind: client agreement. Confidence: high.

### BSL-FACE-003: Edge order

- **Inputs:** the direction `n` of a quad.
- **Behavior:** each direction `n` has four **edge directions** `E1`, `E2`, `E3` and `E4`. `E1`
  and `E2` are opposite. `E3` and `E4` are opposite.

  | `n` | `E1` | `E2` | `E3` | `E4` |
  |-----|------|------|------|------|
  | `down` | `west` | `east` | `north` | `south` |
  | `up` | `east` | `west` | `north` | `south` |
  | `north` | `up` | `down` | `east` | `west` |
  | `south` | `west` | `east` | `down` | `up` |
  | `west` | `up` | `down` | `north` | `south` |
  | `east` | `down` | `up` | `north` | `south` |

- **Postconditions:** a **corner pair** is a pair `(Ea, Eb)`, with `Ea` one of `E1` or `E2`, and
  `Eb` one of `E3` or `E4`. Each corner pair points to one corner of the face. The **corner
  order** is `(E1, E4)`, `(E1, E3)`, `(E2, E3)`, `(E2, E4)`.

The order changes the result of f32 sums in the last bit, and BSL-SMOOTH-003 selects `E1`.

Provenance: `source_suggested_black_box_confirmed` (golden artefact). Kind: client agreement.
Confidence: high.

---

## 3. Choice of the path

### BSL-MODE-001: The smooth path and the flat path

- **Inputs:** the option smooth light, the own state, and the block model of the own state.
- **Behavior:** the client uses the smooth path of section 4 for each quad of the own state
  when all of these are true:
  1. the option smooth light is on;
  2. the state emission of the own state is `0`;
  3. the block model has ambient occlusion. For a block state with more than one model part,
     the chosen variant (`block-model-resolution.md`, BMR-PICK-005) of the first selected part
     gives this flag.

  Else, the client uses the flat path of section 5 for each quad of the own state.
- **Postconditions:** the choice is the same for all quads of one block state.

Provenance: `source_suggested`. Kind: semantic. Confidence: high. Experiment: put
a glowstone block next to a stone block on a floor of stone, with smooth light on. Take a
screenshot. The faces of the glowstone show no dark corners. The faces of the stone show dark
corners where they touch the floor.

---

## 4. The smooth path

All numbers in this section are f32, except light levels and light values, which are integers.

### BSL-SMOOTH-001: Base cell

- **Inputs:** a quad with the direction `n`.
- **Behavior:** the base cell `B` is the cell `n` when the quad is on the boundary
  (BSL-FACE-002). Else, `B` is the own cell.
- **Postconditions:** none.

Provenance: `source_suggested_black_box_confirmed` (golden artefact). Kind: client agreement.
Confidence: high.

### BSL-SMOOTH-002: Edge samples

- **Inputs:** the base cell `B`, the edge directions of the quad (BSL-FACE-003).
- **Behavior:** for each edge direction `E`:
  1. The **edge cell** of `E` is `B + E`.
  2. The **edge shade** of `E` is the occlusion shade of the state of the edge cell.
  3. The **edge light** of `E` is the light of the edge cell under its own state (BSL-IN-003).
  4. The edge `E` is **open** when the cell `B + E + n` is an open cell.
- **Postconditions:** when the quad is on the boundary, the open test reads the cell
  `2n + E`.

Provenance: `source_suggested_black_box_confirmed` (golden artefact). Kind: client agreement.
Confidence: high.

### BSL-SMOOTH-003: Diagonal samples

- **Inputs:** a corner pair `(Ea, Eb)`, and the edge samples.
- **Behavior:**
  1. When `Ea` is not open and `Eb` is not open, the **diagonal shade** is the edge shade of
     `E1`. The **diagonal light** is the edge light of `E1`.
  2. Else, the **diagonal cell** is `B + Ea + Eb`. The diagonal shade is the occlusion shade of
     its state. The diagonal light is the light of the diagonal cell under its own state.
- **Postconditions:** item 1 uses `E1` for all four corner pairs, also for a pair that does not
  contain `E1`. This asymmetry is visible at an inside corner, and the client keeps it.

Provenance: `source_suggested_black_box_confirmed` (golden artefact). Kind: client agreement.
Confidence: high. Experiment: put a stone block on a floor of stone. Put a second
stone block two cells west and one cell north of it, on the floor. Take a screenshot of the west
face of the first block, with a sky light level of `15` everywhere. The lower north corner of
that face is lighter than its lower south corner. Without item 1, the two corners have the same
shade.

### BSL-SMOOTH-004: Centre samples

- **Inputs:** the quad, the base cell `B`, the own state.
- **Behavior:**
  1. The **centre shade** is the occlusion shade of the state of `B`.
  2. The **centre light** is the light of the cell `n` under the state of the cell `n`, when one
     of these is true:
     - the quad is on the boundary;
     - the state of the cell `n` is not solid render.
  3. Else, the centre light is the light of the own cell under the own state.
- **Postconditions:** none.

Provenance: `source_suggested_black_box_confirmed` (golden artefact). Kind: client agreement.
Confidence: high.

### BSL-SMOOTH-005: Corner values

- **Inputs:** a corner pair `(Ea, Eb)`, the edge samples, the diagonal samples and the centre
  samples.
- **Behavior:**
  1. The **corner shade** is `(((shade(Eb) + shade(Ea)) + diagonal shade) + centre shade) ×
     0.25`. `shade(E)` is the edge shade of `E`. The sums use this order.
  2. The **corner light** has a block light value and a sky light value. The client computes
     them from three neighbour lights, the edge light of `Eb`, the edge light of `Ea` and the
     diagonal light, and from the centre light:
     1. When the centre light has a block light level more than `2`, or a sky light level more
        than `2`, the client changes each neighbour light:
        - a neighbour light with block light level `0` and sky light level `0` becomes equal to
          the centre light;
        - else, a neighbour light with sky light level `0` takes the sky light level of the
          centre light.
     2. Each light value is `4 ×` the sum of the four light levels of its kind: three neighbour
        lights and the centre light.
- **Postconditions:** a corner light value is a multiple of `4`, from `0` to `240`. A dark solid
  neighbour does not make a bright face dark, because item 2.1 replaces its light.

Provenance: `source_suggested_black_box_confirmed` (golden artefact). Kind: client agreement.
Confidence: high.

### BSL-SMOOTH-006: Vertex values of a quad that is not partial

- **Inputs:** a quad that is not partial (BSL-FACE-002), the corner values.
- **Behavior:** each vertex takes the corner shade and the corner light of the corner pair that
  points to the corner of the vertex (BSL-FACE-001). The corner pair `(Ea, Eb)` points to the
  side of the face in the direction `Ea` on one in-plane axis, and in the direction `Eb` on the
  other in-plane axis.
- **Postconditions:** the vertex **occlusion** is the corner shade. The client does not clamp
  it.

Provenance: `source_suggested_black_box_confirmed` (golden artefact). Kind: client agreement.
Confidence: high.

### BSL-SMOOTH-007: Vertex values of a partial quad

- **Inputs:** a partial quad, its bounding box, the corner values.
- **Behavior:** for each vertex:
  1. The **point** of the vertex has, on each in-plane axis, the value of `min` or `max` of the
     bounding box. The corner of the vertex (BSL-FACE-001) selects `min` or `max`.
  2. For each in-plane axis with the point value `p`, a corner pair has the **factor** `p` when
     its direction on that axis points to the positive side. Else, it has the factor `1 − p`.
  3. The **weight** of a corner pair is the product of its two factors.
  4. The client sums `corner shade × weight` over the four corner pairs, in the corner order of
     BSL-FACE-003. The vertex occlusion is this sum, clamped to `[0, 1]`.
  5. For each kind of light, the client sums `corner light value × weight` over the four corner
     pairs, in the corner order. The vertex light value is this sum, truncated to an integer.
- **Postconditions:** the vertex values are a bilinear interpolation of the corner values, at
  the point of the vertex. A rotated quad uses its bounding box, not the positions of its
  vertices.

Provenance: `source_suggested_black_box_confirmed` (golden artefact, cases `bottom_slab`, `post`,
`thin_layer`, `inset_in_full_block` and `diagonal`). Kind: client agreement. Confidence: high.

---

## 5. The flat path

### BSL-FLAT-001: Light and occlusion of a flat quad

- **Inputs:** a quad, its cull face, the own state.
- **Behavior:**
  1. When the quad has a cull face `f`, the light of the quad is the light of the cell `f` under
     the own state (BSL-IN-003).
  2. When the quad has no cull face, and the quad is on the boundary (BSL-FACE-002), the light
     is the light of the cell `n` under the own state.
  3. Else, the light is the light of the own cell under the own state.
  4. All four vertices have the occlusion `1.0`. Each vertex light value is `16 ×` the light
     level of its kind.
- **Postconditions:** an emissive own state has the light values `240` and `240`. A block that
  emits light raises its block light value to its own emission.

Provenance: `source_suggested_black_box_confirmed` (golden artefact, fields
`flat_light_with_cull_face` and `flat_light_without_cull_face`). Kind: client agreement.
Confidence: high.

---

## 6. Values of a vertex

### BSL-OUT-001: Shade of a vertex

- **Inputs:** the vertex occlusion, the direction `n` of the quad, its shade override, and the
  cardinal light of the dimension type.
- **Behavior:**
  1. The **face direction** is the shade override when the element has one. Else, it is `n`.
  2. The **face shade** is the value of the face direction in the cardinal light set of the
     dimension type:

     | Set | `down` | `up` | `north` | `south` | `west` | `east` |
     |-----|--------|------|---------|---------|--------|--------|
     | `default` | 0.5 | 1.0 | 0.8 | 0.8 | 0.6 | 0.6 |
     | `nether` | 0.9 | 0.9 | 0.8 | 0.8 | 0.6 | 0.6 |

     The field `cardinal_light` of the dimension type selects the set. The default is
     `default`.
  3. The **occlusion byte** is `floor(occlusion × 255)`, in f32.
  4. The **shade byte** of the vertex is the occlusion byte `×` the face shade in f32, truncated
     to an integer and clamped to `[0, 255]`.
- **Postconditions:** BSL-OUT-004 states how the shade byte forms the pixel colour. A face of
  a full cube on the smooth path has one of the occlusion bytes `51`, `102`, `153`, `204` and
  `255`. On the flat path the occlusion is `1.0`, so the shade byte is `floor(255 × face shade)`
  in f32. For the `default` set the flat shade bytes of `down`, `up`, `north` and `south`, and
  `west` and `east` are `127`, `255`, `204` and `153`. For the `nether` set they are `229`,
  `229`, `204` and `153`.

Provenance: `source_suggested_black_box_confirmed` (golden artefact, fields `smooth_shade` and
`flat_shade`, overworld set only). Kind: client agreement. Confidence: high for the `default`
set, medium for the `nether` set. Experiment for the `nether` set: put a stone
block on the floor of the nether. Take a screenshot. The top face and the bottom face of a
floating stone block have the same brightness.

### BSL-OUT-002: Element emission

- **Inputs:** the vertex light values, the element emission `e` of the quad.
- **Behavior:** when `e` is more than `0`, for each kind of light:
  1. the light level of the vertex is `floor(light value / 16)`;
  2. the new light value is `16 × max(light level, e)`.
- **Postconditions:** the client applies this rule after the smooth path or the flat path. The
  rule raises the sky light value as well as the block light value. It removes the fraction of
  a smooth light value.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment:
put an open eyeblossom in a dark cave, at block light level `0` and sky light level `0`. Take a
screenshot. The petals that the block model marks with `light_emission` show bright, and the
stem shows dark.

### BSL-OUT-003: Triangles of a quad

- **Inputs:** a quad with four vertices `v0`, `v1`, `v2` and `v3`, and their values.
- **Behavior:**
  1. The client draws the quad as two triangles, `(v0, v1, v2)` and `(v2, v3, v0)`. The common
     edge goes from `v0` to `v2`.
  2. In each triangle, the vertex colour of BSL-OUT-004 changes linearly between the three
     vertices. The vertex colour holds the shade and the sampled lightmap colour, so the
     interpolation applies to the colour and not to the light values. The client does not
     interpolate across the full quad.
- **Postconditions:** the diagonal of a face does not change with the occlusion of its corners.
  A mesh that merges full cube faces into one larger face must give each block face the values
  of these two triangles.

Provenance: `source_suggested`. Kind: client agreement. Confidence: high.
Experiment: put one stone block on a floor of stone. Put a second stone block diagonal to it on
the floor, so one corner of a floor face is dark. Take a screenshot from above. The dark area of
the floor face is a triangle on one side of the diagonal from its vertex 0 to its vertex 2.

### BSL-OUT-004: Pixel colour of a block face

- **Inputs:** the shade byte `b` of each vertex (BSL-OUT-001), the tint colour of the face, the
  lightmap colour of each vertex (BSL-OUT-005) and the texel of the face texture.
- **Behavior:**
  1. The vertex colour has the red, green and blue channels
     `tint × b / 255 × lightmap colour`, per channel. The tint colour is white when the face has
     no tint index.
  2. The alpha channel of the tint colour has no effect. The alpha of the vertex colour is `1`.
  3. The client interpolates the vertex colour across each triangle (BSL-OUT-003).
  4. The pixel colour is the texel multiplied by the interpolated vertex colour, per channel.
- **Postconditions:** the tint and the shade byte are two separate inputs. A face with the tint
  index of a grass block and the shade byte `204` shows the texel `× tint × 0.8`, before the
  lightmap. The shade byte does not truncate any channel of the tint colour.

Provenance: `source_suggested`. Kind: client agreement. Confidence: medium. Experiment: put a
leaf block at the biome colour `(0.5, 0.6, 0.4)` in daylight. Take a screenshot. A leaf face of
the north direction shows the texel colour `× tint × 0.8`, and a leaf face of the up direction
shows the texel colour `× tint × 1.0`.

### BSL-OUT-005: Lightmap sample of a vertex

- **Inputs:** the block light value `B` and the sky light value `S` of the vertex, each from
  `0` to `240` (BSL-SMOOTH-007, BSL-FLAT-001, BSL-OUT-002).
- **Behavior:**
  1. The sample coordinate on each axis is `clamp(v / 255 + 1/32, 1/32, 31/32)`, with `v = B` on
     the horizontal axis and `v = S` on the vertical axis.
  2. The client reads the lightmap at this coordinate, with linear filtering and with the
     coordinate clamped to the edge.
  3. The lightmap colour of the vertex is the colour that this read returns.
- **Postconditions:** a light value of `0` reads the centre of the first texel. A light value
  of `240` reads the centre of the last texel, because the clamp bounds the coordinate. A light
  value between two multiples of `16` reads a blend of two texels. An entity or a block entity
  that carries a pair of packed light values uses the same formula for each value.

Provenance: `source_suggested`. Kind: client agreement. Confidence: medium. Experiment: put a
torch in a dark cave. Take a screenshot of a floor face at a distance of two cells. The colour
changes smoothly with the distance, and no step of the colour is larger than the step between
two neighbouring light levels.

### BSL-OUT-006: Quantised placement of a block quad

- **Inputs:** the position of the drawn block in its section, and the offset of the block
  model (grass, ferns, flowers and other blocks that have a random offset).
- **Behavior:**
  1. The client places the quads of a block at the block position plus the offset of the block
     model. The vertex positions of the quad stay in block space (BSL-FACE-001).
  2. The client rounds each coordinate `c` of this placement to a multiple of `1/15` block,
     half up: `floor(c × 15 + 0.5) / 15`.
- **Postconditions:** the placement of a block without an offset does not change, because a
  block position is a whole number. The placement of a block with an offset differs from the
  unrounded placement by at most `1/30` block on each axis. The vertex positions inside the quad
  do not change.

Provenance: `source_suggested`. Kind: client agreement. Confidence: low. Experiment: put
poppies in a row on a grass field. Take a screenshot. Measure the offset of each flower from the
centre of its cell. Each offset is a multiple of `1/15` block.

---

## 8. Intentional deviations

None.

---

## 9. Unresolved

1. BSL-IN-001: the reference reads the light of a cell in an unloaded section from its light
   engine. This document does not state the light of such a cell. The light engine
   specification states it.
2. BSL-OUT-001: the golden artefact has only the `default` cardinal light set. A dump with the
   `nether` set confirms that row.
3. BSL-OUT-006: the rule has no black-box evidence. The placement of a fluid quad is not
   stated. An experiment with a screenshot of a poppy field measures the step.
