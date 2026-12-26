# Block selection outline and break cracks in the client: behavioural specification

| Field | Value |
|-------|-------|
| Version | see `assets/minecraft/version.json` |

This document states how the vanilla client draws the block selection outline and the block break
crack overlay. It does not prescribe an architecture.

## 0. Conventions

### 0.1 Terms

- **Client**, **vanilla client**, **player**, **block target**, **entity target**, **miss**,
  **outline shape**, **frame**: as `client-block-breaking.md`, section 0.1 and section 10, define
  them.
- **Crack stage**: an integer from 0 to 9 that selects one crack texture (`CBK-SRV-007`,
  `CBK-DST-002`).
- **Frame target**: the target that the client computes for the current frame from the interpolated
  camera pose (`CBK-TGT-001`).
- **HUD hidden state**: the client state in which the HUD is hidden (default toggle key F1).
- **Improved Transparency**: the video option `options.improvedTransparency` (`client-menu.md`,
  `MENU-VAL-012`).
- **High-contrast outline**: the accessibility option `highContrastBlockOutline` (section 1).
- **Block centre**: the world point `(x + 0.5, y + 0.5, z + 0.5)` for a block position `(x, y, z)`.
- **Baked block model**: the quads of a block state after model resolution and baking
  (`block-model-resolution.md`).
- **Opaque terrain pass**: the draw pass for solid and cutout terrain sections.
- **Translucent terrain pass**: the draw pass for translucent terrain sections, such as water,
  ice, and stained glass.
- **Screen-space pixel**: one pixel of the framebuffer before any GUI scale.
- **Framebuffer width** (`W`): the width of the world framebuffer in screen-space pixels.
- **Double-multiplicative blend**: the colour blend where each channel becomes
  `clamp(src * dst + dst * src, 0, 1)`, which is `clamp(2 * src * dst, 0, 1)`.
- **Depth bias**: a depth offset that pulls a primitive toward the camera during the depth test,
  given as a slope factor and a constant unit count.
- **Fog mix**: the linear colour mix toward the fog colour (`CFOG-MIX-001`, step 4).
- **Menu block**: a block state that opens a container or interaction menu when a player uses it.
- **Portal block**: `minecraft:nether_portal`, `minecraft:end_portal`, or `minecraft:end_gateway`.
- **Invisible render block**: a block that has no baked block model for its world geometry
  (`CBV-CRK-006`).
- **Globally rendered block entity**: a block entity that the client draws without section culling,
  for example a beacon, a structure block, or a test instance block.

### 0.2 Provenance, confidence, and observer

The labels of `registry.md`, section 0.3, apply. The kinds of rule are those of `README.md`,
section "Semantics, not accidents". Unless a rule names another observer, the observer is a player
who views the rendered frame, or a screenshot of that frame.

### 0.3 ID prefixes

| Prefix | Subject |
|--------|---------|
| `CBV-VIS` | frame timing and options shared by block visuals |
| `CBV-OUT` | the block selection outline |
| `CBV-CRK` | the block break crack overlay |
| `CBV-EXP` | experiments against the vanilla client |
| `CBV-DEV` | intentional deviations from the reference |

### 0.4 Scope

In scope: the visibility, geometry, appearance, blend state, depth state, render order, fog, and
options for the block selection outline and the block break crack overlay.

Out of scope, one line for each:

- Raycast targeting, attack input, creative or survival progression, packets, prediction, and light
  updates (`docs/spec/client-block-breaking.md`).
- Block break particles and sounds (`CBK-EFF-001` to `CBK-EFF-004`, future particle and sound
  specifications).
- Fog parameter and fog value calculation (`docs/spec/client-fog.md`).

### 0.5 Artefacts cited

- The language file `assets/minecraft/lang/en_us.json` (translation keys for
  `options.accessibility.high_contrast_block_outline`).
- The block crack textures `assets/minecraft/textures/block/destroy_stage_0.png` to
  `destroy_stage_9.png` and `destroy_oit_stage_0.png` to `destroy_oit_stage_9.png`.
- The client shaders `assets/minecraft/shaders/core/rendertype_lines.vsh`,
  `rendertype_lines.fsh`, `rendertype_crumbling.vsh`, and `rendertype_crumbling.fsh`.

---

## 1. Options and frame target

### CBV-VIS-001: High-contrast outline option

- **Observer:** a player in "Accessibility Settings" (`client-menu.md`, `MENU-ACC-001`) or a user
  who inspects `options.txt`.
- **Behavior:**
  1. The option key in `options.txt` is `highContrastBlockOutline`.
  2. Its value is a boolean. The default value is `false` (off).
  3. Its caption key is `options.accessibility.high_contrast_block_outline` ("High Contrast Block
     Outlines").
  4. Its tooltip key is `options.accessibility.high_contrast_block_outline.tooltip` ("Enhances the
     block outline contrast of the targeted block.").
  5. The option sits at the end of the option list of "Accessibility Settings" (`MENU-ACC-001`,
     step 3).
- **Postconditions:** with the default options, the client draws the normal outline of
  `CBV-OUT-004`. With the option set to `true`, the client draws the two-pass outline of
  `CBV-OUT-005`.

Provenance: `source_suggested`. Kind: layout. Confidence: high.

---

## 2. The block selection outline

### CBV-OUT-001: Outline visibility

- **Observer:** a player who looks at blocks, entities, fluids, or sky in each game mode.
- **Inputs:** the frame target (`CBK-TGT-001`); the camera entity; the HUD hidden state; the game
  mode and build ability of the player; the main-hand item; the world border bounds.
- **Behavior:** the client draws the selection outline only when all of these conditions are true:
  1. Block outline rendering is enabled for the frame.
  2. The camera entity is a player.
  3. The HUD hidden state is false (HUD is visible).
  4. The frame target is a block target (not a miss and not an entity target).
  5. The block state at the target position is not air (`minecraft:air`, `minecraft:cave_air`, or
     `minecraft:void_air`).
  6. The target position lies inside the world border.
  7. When the player cannot build (adventure mode or spectator mode), the mode rule applies:
     - In spectator mode, the targeted block must be a menu block or a portal block.
     - In adventure mode, the main-hand item must be non-empty, and its `minecraft:can_break` or
       `minecraft:can_place_on` component must accept the block at the target position.
- **Postconditions:**
  - In survival mode and creative mode, every targeted non-air block inside the world border shows
    an outline while the HUD is visible.
  - Because the outline uses the frame target, it moves smoothly with camera rotation between ticks.
  - Fluids and other blocks with an empty outline shape are ignored by the ray (`CBK-TGT-006`) and
    do not receive an outline.
  - Hiding the HUD (F1) hides the outline.
  - Looking at a non-menu, non-portal block in spectator mode shows no outline.
  - Looking at a block in adventure mode with an empty hand shows no outline.
- **Edge cases:** a waterlogged block receives the outline of its solid block state, because the
  ray ignores the water (`CBK-TGT-006`).

Provenance: `source_suggested`. Kind: semantic. Confidence: high.

### CBV-OUT-002: Outline edge geometry

- **Observer:** a player who targets full cubes and non-full blocks such as slabs, stairs, fences,
  walls, panes, and plants.
- **Inputs:** the outline shape of the block state at the target position, resolved for that
  position and the camera entity.
- **Behavior:**
  1. The client derives the outline segments from the outline shape in block-local coordinates. It
     must not expand the shape outward in world space.
  2. On the discrete voxel grid of the outline shape, each axis-aligned unit grid edge is tested
     against the four voxel cells that share that edge. The edge belongs to the outline only when:
     - exactly 1 of the 4 cells is filled;
     - exactly 3 of the 4 cells are filled; or
     - exactly 2 diagonally opposite cells are filled.
  3. Adjacent collinear outline segments on the same line merge into one segment.
  4. When the outline shape is empty, no segment is drawn.
- **Postconditions:**
  - A full cube produces 12 edges at the exact coordinates `[0, 1]³` of the block cell.
  - Interior edges shared by two coplanar filled faces are omitted.
  - Two diagonally opposite boxes that touch along an edge keep that edge.
  - A double slab, stair, or connected fence shows its unified outer silhouette without internal
    seam edges.

Provenance: `source_suggested`. Kind: semantic. Confidence: high.

### CBV-OUT-003: Camera-space depth separation

- **Observer:** a player who inspects the outline edges against coplanar block faces at close and
  far distances.
- **Inputs:** the vertex positions of `CBV-OUT-002` in camera-relative coordinates; the projection
  mode.
- **Behavior:** to prevent z-fighting without world-space inflation, the client applies two
  view-space transforms to the outline vertices:
  1. A layering transform on the model-view matrix: in perspective projection, multiply `x`, `y`,
     and `z` by `1 - 1/4096` (`4095/4096`). In orthographic projection, translate `z` toward the
     camera by `1/512`.
  2. A uniform scale of `1 - 1/256` (`255/256`) applied to the transformed vertex position before
     projection.
- **Postconditions:** the outline sits slightly closer to the camera than the coplanar block face.
  The offset scales proportionally with distance from the camera.

Provenance: `source_suggested`. Kind: semantic. Confidence: high.

### CBV-OUT-004: Normal outline appearance

- **Observer:** a player with `highContrastBlockOutline` set to `false`.
- **Inputs:** the framebuffer width `W`; the option Improved Transparency.
- **Behavior:** the client draws the edges of `CBV-OUT-002` in one pass:
  - Colour: black with alpha `102/255` (ARGB `0x66000000`, approximately `0.4` opacity).
  - Line width: `max(2.5, W / 1920.0 * 2.5)` screen-space pixels.
  - Blend mode: standard alpha blend (`src.rgb * src.a + dst.rgb * (1 - src.a)` for colour;
    `src.a + dst.a * (1 - src.a)` for alpha).
  - Depth test: pass when the fragment depth is closer than or equal to the scene depth.
  - Depth write: enabled when Improved Transparency is off; disabled when Improved Transparency is
    on.
  - Back-face culling: disabled.
- **Postconditions:**
  - At `W ≤ 1920`, the line width is `2.5` screen-space pixels.
  - At `W = 3840`, the line width is `5.0` screen-space pixels.
  - Solid blocks in front of a targeted block occlude the hidden edges of the outline.

Provenance: `source_suggested`. Kind: layout. Confidence: high.

### CBV-OUT-005: High-contrast outline appearance

- **Observer:** a player with `highContrastBlockOutline` set to `true`.
- **Inputs:** the framebuffer width `W`.
- **Behavior:** the client draws the edges of `CBV-OUT-002` in two opaque passes, in this order:
  1. **Outer pass:**
     - Colour: opaque black (ARGB `0xFF000000`, `#000000` at alpha `255/255`).
     - Line width: fixed `7.0` screen-space pixels (does not scale with `W`).
     - Blend mode: none (replaces destination colour and alpha).
     - Depth test: pass when closer than or equal to the scene depth.
     - Depth write: enabled.
     - Depth bias: none.
     - Back-face culling: disabled.
  2. **Inner pass:**
     - Colour: opaque cyan (ARGB `0xFF57FFE1`, `#57FFE1` at alpha `255/255`).
     - Line width: `max(2.5, W / 1920.0 * 2.5)` screen-space pixels (same as `CBV-OUT-004`).
     - Blend mode: none (replaces destination colour and alpha).
     - Depth test: pass when closer than or equal to the scene depth.
     - Depth write: enabled.
     - Depth bias: slope factor `1.0`, constant units `1.0` toward the camera.
     - Back-face culling: disabled.
- **Postconditions:** the cyan inner line sits centred on top of the wider black outer line, with
  no z-fighting between the two passes.

Provenance: `source_suggested`. Kind: layout. Confidence: high.

### CBV-OUT-006: Outline render order and fog

- **Observer:** a player who targets opaque and translucent blocks with Improved Transparency off or
  on, or in heavy fog.
- **Inputs:** the outline mode (`CBV-OUT-004` or `CBV-OUT-005`); whether the targeted block model
  is translucent; the option Improved Transparency; the fog parameters of the frame.
- **Behavior:**
  1. **Fog:** every outline pixel takes the linear fog mix of `CFOG-DRAW-003` ("the block outline
     and the crack of a block that the player breaks"). Improved Fog and Improved Transparency do
     not change the fog formula for the outline.
  2. **Render order with Improved Transparency off.** The client draws in this order:
     1. the opaque terrain and the opaque features;
     2. the high-contrast outline, on every block;
     3. the name tags and the text in the world, such as the text of a sign;
     4. the normal outline of an opaque or cutout block;
     5. the translucent terrain;
     6. the normal outline of a translucent block. The translucent terrain writes the depth, so
        a nearer translucent face hides the part of this outline behind it;
     7. the clouds, the weather and the world border.
  3. **Render order with Improved Transparency on.** The high-contrast outline keeps its place. The
     normal outline takes part in the translucent order-independent composition pass
     (`CFOG-TIME-002`, step 4.3), as the name tags and the text do.
  4. **Translucent block:** a block state is translucent when its model has a translucent face. For a
     model with more than one variant, a translucent face in any variant is sufficient. The variant
     at the position of the block has no effect.
- **Postconditions:**
  - In normal mode, the outline of a glass block or ice block draws over the faces of that block
    that point to the camera. These faces hide the edges behind them.
  - A normal outline in front of a sign or a name tag darkens the text. It does not cut a gap into
    the text.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium.

---

## 3. The block break crack overlay

### CBV-CRK-001: Crack stages and texture sequences

- **Observer:** a player who breaks a block or watches another player break a block.
- **Inputs:** the crack stage (`CBK-SRV-007`, `CBK-DST-002`); whether the target surface is
  translucent; the option Improved Transparency.
- **Behavior:**
  1. Valid crack stages are the integers `0` through `9` inclusive. A value outside `0..=9` draws
     no crack.
  2. For opaque and cutout block models, and for translucent surfaces when Improved Transparency is
     off, stage `s` uses `assets/minecraft/textures/block/destroy_stage_<s>.png`.
  3. For translucent block models and translucent block-entity layers when Improved Transparency is
     on, stage `s` uses `assets/minecraft/textures/block/destroy_oit_stage_<s>.png`.
- **Postconditions:** stage `0` is the lightest initial crack pattern and stage `9` is the densest
  pattern before the block breaks. All 20 textures are 16 × 16 pixel PNG images.

Provenance: `source_suggested`. Kind: semantic. Confidence: high.

### CBV-CRK-002: Crack distance cutoff and stage selection

- **Observer:** a player who moves toward or away from a block that is being broken.
- **Inputs:** the camera position; the active crack entries for each block position (`CBK-SRV-007`,
  `CBK-DST-002`).
- **Behavior:**
  1. For each block position with one or more active crack entries, compute the squared distance
     from the camera position to the block centre.
  2. If the squared distance is strictly greater than `1024.0` (distance greater than `32` blocks),
     do not draw the crack for that position.
  3. Otherwise, select the single crack stage given by `CBK-DST-003` (highest stage; tie-break by
     highest entity id).
- **Postconditions:** a crack at `32.0` blocks from the block centre is visible; a crack at `32.1`
  blocks is hidden.

Provenance: `source_suggested`. Kind: semantic. Confidence: high.

### CBV-CRK-003: Baked model geometry and decal UV projection

- **Observer:** a player who breaks full cubes, slabs, stairs, fences, glass panes, carpets, and
  blocks with random visual offsets such as tall grass or bamboo.
- **Inputs:** the block state and position of a block with a crack stage; its baked block model
  parts selected with the block's deterministic position seed; its visual offset.
- **Behavior:**
  1. Translate the crack draw to the block position relative to the camera, plus the block state's
     visual offset.
  2. Draw every directional quad and every unculled quad of the baked block model parts. Do not
     substitute a unit cube for a non-full block.
  3. Set the vertex colour to opaque white (`#FFFFFFFF`) and ignore the world lightmap and entity
     overlay for the crack texture.
  4. Replace the baked model texture coordinates with projected decal coordinates derived from the
     block-local vertex position `(x, y, z)` and the nearest cardinal direction of the block-local
     vertex normal:

     | Nearest face normal | Decal `(u, v)` |
     |---------------------|----------------|
     | up (`+Y`) | `(x, z)` |
     | down (`-Y`) | `(x, -z)` |
     | north (`-Z`) | `(-x, -y)` |
     | south (`+Z`) | `(x, -y)` |
     | west (`-X`) | `(-z, -y)` |
     | east (`+X`) | `(z, -y)` |

  5. Sample the crack texture with wrap addressing so negative coordinates tile seamlessly over the
     unit block cell.
- **Postconditions:** non-full blocks display cracks strictly on their own rendered model faces, at
  one full crack texture tile per block unit.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium.

### CBV-CRK-004: Crack alpha discard, blend mode, depth state, culling, and fog

- **Observer:** a player who views cracks on light, dark, opaque, and distant blocks.
- **Inputs:** a crack fragment sampled from the texture of `CBV-CRK-001`; the fog parameters of
  the frame.
- **Behavior:**
  1. **Alpha discard:** discard any fragment whose sampled texture alpha is strictly less than
     `0.1`.
  2. **Fog:** apply the linear fog mix of `CFOG-DRAW-003` to the crack colour before blending.
  3. **Classic blend mode** (used whenever the crack does not run in the Improved Transparency
     composition pass): use the double-multiplicative blend for RGB (`src.rgb * dst.rgb +
     dst.rgb * src.rgb`), and replace destination alpha with `src.a` (`src.a * 1 + dst.a * 0`).
  4. **Depth test:** pass when the fragment depth is closer than or equal to the scene depth.
  5. **Depth write:** disabled.
  6. **Depth bias:** slope factor `1.0`, constant units `10.0` toward the camera.
  7. **Back-face culling:** enabled.
- **Postconditions:**
  - Transparent texels around the crack pattern leave the block surface unchanged.
  - Because `2 * 0.5 * dst = dst`, mid-gray (`0.5`) texels are neutral, darker texels darken the
    underlying block, and lighter texels brighten crack highlights.
  - The depth bias prevents z-fighting against the coplanar block face underneath.
  - The crack never hides later translucent geometry in the depth buffer.

Provenance: `source_suggested`. Kind: semantic. Confidence: high.

### CBV-CRK-005: Crack render order relative to terrain

- **Observer:** a player who breaks opaque blocks and translucent blocks (such as glass or ice)
  with Improved Transparency off or on.
- **Inputs:** whether the cracked block model is translucent; the option Improved Transparency.
- **Behavior:**
  1. Cracks on opaque and cutout block models draw immediately after the opaque terrain pass and
     before the translucent terrain pass.
  2. Cracks on translucent block models draw as follows:
     - With Improved Transparency off, they draw in the translucent feature pass, after translucent
       block and item features and before the translucent terrain pass.
     - With Improved Transparency on, they participate in the order-independent translucent
       composition pass (`CFOG-TIME-002`, step 4.3) using the textures of `CBV-CRK-001`, step 3.
- **Postconditions:** cracks on an opaque block behind water or stained glass remain visible
  through the translucent surface.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium.

### CBV-CRK-006: Blocks and block entities that skip or special-case cracks

- **Observer:** a player who breaks fluids, barriers, portals, light blocks, chests, signs,
  banners, shulker boxes, or beacons.
- **Inputs:** the block state at the cracked position; any block entity at that position.
- **Behavior:**
  1. The baked-model crack pass of `CBV-CRK-003` skips all invisible render blocks. These are:
     - `minecraft:air`, `minecraft:cave_air`, and `minecraft:void_air`;
     - `minecraft:barrier`;
     - `minecraft:bubble_column`;
     - `minecraft:end_gateway` and `minecraft:end_portal`;
     - `minecraft:light`;
     - `minecraft:water` and `minecraft:lava`;
     - `minecraft:structure_void`;
     - `minecraft:moving_piston`.
  2. For a visible block entity in a compiled chunk section (section visibility `>= 0.3`), the
     client applies the crack stage selected by `CBV-CRK-002` to each model layer whose material
     opts into crumbling. Examples include chests, shulker boxes, banners, bells, signs, hanging
     signs, conduits, enchanting table books, lectern books, skulls, and copper golem statues.
     The block entity overlay uses the same texture sequence (`CBV-CRK-001`), decal UV projection
     (`CBV-CRK-003`), blend state, depth bias, and culling (`CBV-CRK-004`).
  3. Globally rendered block entities never receive a crack overlay.
- **Postconditions:** water, lava, barriers, portals, light blocks, structure voids, and moving
  pistons show no baked-model crack. A chest shows cracks on its chest box and lid model while a
  player breaks it.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium.

---

## 4. Experiments

The rules keep the label `source_suggested` until an artefact of these experiments is in the
repository (`README.md`, section "Experiments").

### CBV-EXP-01: Outline visibility across modes and HUD state

- **Steps:**
  1. Stand within 3 blocks of a stone block in survival mode, creative mode, adventure mode (empty
     hand, then holding a tool with `minecraft:can_break` accepting stone, then holding a block
     with `minecraft:can_place_on` accepting stone), and spectator mode.
  2. In spectator mode, look at stone, a chest, and a nether portal.
  3. In survival mode, toggle HUD hidden (F1), look at an entity, look at water, and look at a
     block outside the world border.
- **Expected result:** the outline appears and disappears exactly as `CBV-OUT-001` states.

### CBV-EXP-02: Outline geometry on non-full blocks and depth offset

- **Steps:**
  1. Look at a full stone block, a bottom slab, a stair block, a connected fence, and a double
     slab from 1 block and from 4 blocks away.
  2. Capture a close-up screenshot of each outline.
- **Expected result:** edges follow the merged outline shape silhouette with no internal coplanar
  seam edges (`CBV-OUT-002`), and no edge z-fights with the face underneath (`CBV-OUT-003`).

### CBV-EXP-03: Normal and high-contrast outline appearance

- **Steps:**
  1. Set the window framebuffer width to 1280, 1920, and 3840 pixels.
  2. Look at a stone block with `highContrastBlockOutline` set to `false` and capture a screenshot.
  3. Set `highContrastBlockOutline` to `true` and capture a screenshot at each width.
- **Expected result:** normal mode draws `#000000` at alpha `102/255` with width
  `max(2.5, W / 1920 * 2.5)` (`CBV-OUT-004`). High-contrast mode draws opaque `#000000` width `7.0`
  under opaque `#57FFE1` width `max(2.5, W / 1920 * 2.5)` (`CBV-OUT-005`).

### CBV-EXP-04: Crack stages, geometry, and UV mapping

- **Steps:**
  1. Start breaking a stone block, a slab, a stair block, a fence, and a flower (tall grass or
     poppy) in survival mode with a weak tool.
  2. Capture screenshots across stages 0 through 9.
  3. Verify the decal orientation on all six faces of a full block.
- **Expected result:** stages progress through `destroy_stage_0..9` (`CBV-CRK-001`), cracks wrap
  strictly onto each non-full model's own faces and follow the visual offset, and face UVs match
  `CBV-CRK-003`.

### CBV-EXP-05: Crack blend mode, distance cutoff, and render order

- **Steps:**
  1. Have another client or command send `block_destruction` with stage 5 on a white block (snow),
     a mid-tone block (stone), and a dark block (obsidian).
  2. Move the camera from 31.0 blocks to 33.0 blocks from the block centre.
  3. Observe a crack on stained glass with Improved Transparency off and on.
- **Expected result:** cracks darken dark texels and brighten light highlight texels by the
  double-multiplicative blend (`CBV-CRK-004`), vanish beyond 32.0 blocks (`CBV-CRK-002`), and
  follow the render order of `CBV-CRK-005`.

### CBV-EXP-06: Cracks on special blocks and block entities

- **Steps:**
  1. Send `block_destruction` with stage 6 to a barrier, water, end portal, chest, and beacon.
  2. Capture screenshots from 5 blocks away.
- **Expected result:** barrier, water, and end portal show no crack; the chest shows the
  crack overlay on its model; the beacon shows cracks on its baked block model (glass shell and
  base) while its globally rendered beam block-entity layer receives no crack (`CBV-CRK-006`).

---

## 5. Intentional deviations

### CBV-DEV-001: Block entity cracks obey the 32-block distance cutoff

- **Rule:** `CBV-CRK-002` applied to `CBV-CRK-006`, step 2.
- **Reference:** the baked-model crack extraction rejects positions with squared distance to block
  centre greater than `1024.0`, but the block entity extraction does not apply that distance check.
  A cracked chest or sign in a visible compiled section can therefore show cracks beyond 32
  blocks.
- **Reason:** `CBK-DST-003` states a single 32-block cutoff for all block cracks. Applying it
  uniformly keeps baked-model cracks and block entity cracks consistent.
- **Visible to the client:** yes, only when a cracked block entity is visible more than 32 blocks
  from the camera (and within its block entity render distance).
- **Bug reference:** none.
- **Test:** a differential test skips block entity crack comparisons beyond 32 blocks from the
  block centre.

### CBV-DEV-002: The normal outline of an opaque block has a fixed place in the frame

- **Rule:** `CBV-OUT-006`, step 3, the normal outline.
- **Reference:** the outline takes part in the order-independent composition. The order of the
  draws has no effect.
- **Reason:** mcrs composites the translucent layers in a fixed order (`CFOG-DEV-002`). The outline
  follows the order of Improved Transparency off, with no depth write (`CBV-OUT-004`).
- **Visible to the client:** yes, where a translucent layer and the outline cover one pixel.
- **Bug reference:** none.
- **Test:** a differential test compares only the outline pixels with no other translucent layer.

### CBV-DEV-003: A translucent face does not hide the normal outline of a translucent block

- **Rule:** `CBV-OUT-006`, step 2, item 6, the normal outline of a translucent block with Improved
  Transparency off.
- **Reference:** the translucent terrain writes the depth. A nearer translucent face hides the part
  of the outline behind it. Examples are the front face of the block and water in front of it.
- **mcrs:** the translucent terrain writes no depth. All 12 edges of the outline show, and they show
  over nearer translucent faces.
- **Reason:** the depth write belongs to the draw of the translucent terrain. mcrs draws its faces
  in its own order (`CFOG-DEV-002`).
- **Visible to the client:** yes.
- **Bug reference:** none.
- **Test:** a differential test does not compare the outline pixels behind a translucent face.

---

## 6. Unresolved

1. **Fog interaction with the double-multiplicative crack blend** (`CBV-CRK-004`, step 2 and
   `CFOG-DRAW-003`): because `rendertype_crumbling` mixes the crack texture toward the fog colour
   before multiplying by `2 * dst`, heavy bright fog pushes neutral `0.5` texels above `0.5` and
   brightens distant cracked blocks instead of fading them into the fog colour. Decide whether mcrs
   reproduces this fog-before-multiply order strictly (`CFOG-DRAW-003`) or records a deviation to
   blend crack darkness toward neutral gray in fog.
2. **Order-independent transparency for translucent cracks** (`CBV-CRK-001`, step 3 and
   `CBV-CRK-005`, step 2): when Improved Transparency is on, the reference switches translucent
   cracks to `destroy_oit_stage_0..9` inside its OIT pass. Align this with the decision of
   `CFOG-DEV-002` (fixed composite order vs depth-ordered OIT).
3. **Block entity crack coverage list** (`CBV-CRK-006`, step 2): this document states the rule for
   block entities that opt into crumbling. Enumerating every block entity layer in a table waits on
   the completion of `block-entity-models.md`.
4. **Outline shapes that depend on more than the block state** (`CBV-OUT-002`): the outline shape
   of some blocks also depends on the position (a visual offset, such as that of a flower or of
   bamboo), on the held item (scaffolding and light blocks) or on a block entity (an open shulker
   box). mcrs takes the shape from the block state alone. The ray of `CBK-TGT-001` has the same
   gap, so the ray and the outline agree. One change must correct both.
5. **World border** (`CBV-OUT-001`, step 6): the outline of mcrs does not test the world border.
6. **Block entity data in the adventure rule** (`CBV-OUT-001`, step 7): a `minecraft:can_break` or
   `minecraft:can_place_on` predicate can test the data of a block entity. The vanilla client tests
   the data that it received for that block entity. mcrs keeps only the text of signs on the client,
   so the outline does not show for such a predicate, and the server can still accept the action.
