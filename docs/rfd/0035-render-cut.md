# RFD 35: Cut the render, model, mesh and entity view crates

- Authors: andreypfau
- State: prediscussion
- Labels: crate, render

This RFD gives the design that closes six `wide-directory` findings: `render`, `model`, `mesh`,
`entity_render`, `entity_model` and `entity_visual`. Four crates get a cut with a witness for
each pair. `render` and the GPU part of `entity_render` have no cut with a witness today. For
them this RFD gives the change of design that removes the cause. Read this RFD before you split
one of the six crates, move one of their files, or add a file to one of the new crates.

Names in this RFD drop the prefix `mcrs_minecraft_`. This RFD holds no code.

## Problem

The baseline `.deslop-please.allow` holds one line for each of the six crates. The limit of RFD 14
is 15 entries in `src/`.

| Crate | Directory | Entries of `src/` | Crates above it |
|---|---|---|---|
| `render` | `crates/render/world` | 53 | 7 |
| `entity_render` | `crates/render/entity` | 39 | 3 |
| `model` | `crates/render/world` | 26 | 10 |
| `mesh` | `crates/render/world` | 25 | 14 |
| `entity_visual` | `crates/rules/entity` | 21 | 12 |
| `entity_model` | `crates/render/entity` | 20 | 13 |

RFD 26 gives a direction only for `render`. The other five crates follow its criteria without a
change (determination 8 of RFD 26).

## What is known

The author read the facts on the branch `d2-rfd-render` at commit `a8f72dfd5`. Each `cargo`
command ran with `CARGO_BUILD_RUSTC_WRAPPER=` in the environment and with the lint driver built.

### The commands

- Entries: `ls <crate>/src | wc -l`. The count includes `lib.rs` and the directory `shaders/`.
- Crates above: `cargo tree -i <crate> -e normal --workspace --prefix none | cut -d' ' -f1 | sort -u`.
  The count in the table excludes the crate itself.
- Stand-alone tree:
  `cargo tree -p <crate> -e normal --prefix none --config 'resolver.feature-unification="selected"'`.
- Edges between files: a scratch script read each `crate::` and `super::` path of each file,
  with the test module removed. It resolved each name to the file that defines the item.
- Users: the same script read each `mcrs_minecraft_<crate>::` path in the `src/` of each crate
  of `crates/`, with the test module removed. It added the parts that a user gets through
  another user, from the stand-alone tree of the user.
- The script is not in a commit. Its results are a search of text, not a build. Each cut pull
  request repeats the check with the command of RFD 14.

### The stand-alone trees

| Crate | Crates in the tree | The tree holds | The tree does not hold |
|---|---|---|---|
| `mesh` | 40 | `volume` | Bevy, `wgpu`, `tokio` |
| `entity_model` | 22 | `pack_file`, `serde_json` | Bevy, `wgpu` |
| `entity_visual` | 107 | `registries`, `item_component` | Bevy, `tokio` |
| `model` | 257 | `bevy_asset`, `bevy_image`, `client_jar`, `mesh`, `entity_model` | `wgpu`, `bevy_render`, `tokio` |
| `render` | 256 | `wgpu`, `bevy_render`, `bevy_window`, `mesh` | `tokio`, `model` |
| `entity_render` | 368 | `wgpu`, `bevy_render`, `render`, `model`, `entity_visual` | `tokio` |
| `gui_figure` | 513 | `wgpu` and `render`, only through `entity_render` | |
| `entity_animation` | 24 | `entity_model` | Bevy, `wgpu` |
| `molang_gpu` | 7 | | Bevy, `wgpu`, `naga` |

The command `cargo tree -p mcrs_minecraft_gui_figure -i wgpu` shows the path of `gui_figure`.

### Other facts

- No open pull request changes a file of the six crates. The command was `gh pr list --state
  open` with the file list of each pull request. Pull request 1158 changes RFD 5 only.
- No crate of the six is in `tools/mcrs_minecraft_update/src/owners.rs`. A file move is not
  undone by the generator.
- `entity_render` has a `build.rs`. It reads `assets/mcrs/entity` and writes the table that
  `repository_pack.rs` includes. The script moves with that file.
- Eight pages of `docs-site` name a path of the six crates: `crates/overview.mdx`,
  `client/rendering.mdx`, `client/overview.mdx`, `client/env-vars.mdx`, `reference/env-vars.mdx`
  and `reference/glossary.mdx` in English, and `contributing/build-and-test.mdx` in English and
  in Russian.
- `.agents/rules/rendering.md` names the paths of `render`, `entity_render`, `mesh` and `model`
  in its header. `AGENTS.md` names the same crates in the table of rules.
- `gui_render` has 16 entries by `ls`. Thus it cannot take one more file.
- `crates/rules/entity` holds 7 crates. `crates/render/world` holds 5, `crates/render/entity`
  holds 3, and `crates/render/gui` holds 8.

### `mesh`

`lib.rs` has 702 lines. It holds `Draw`, `SectionMesh`, the constants of a section, the sink of
the mesher and the fixtures of the unit tests. No file uses Bevy.

| User | Items that it names |
|---|---|
| `render` | `Draw`, `DrawKind`, `Group`, `QuadFormat`, `GROUP_QUADS`, `SECTION_SIZE`, `face_shade`, `pass::Pass`, the constants of `pack`, `tint::BIOME_TINTS` |
| `render_probe` | `DrawKind` |
| `entity_render` | `face_shade` |
| `model` | `BlockInfo`, `FaceShapes`, `Fluid`, `SideCells`, `CubeFace`, `ModelQuad`, `StateVariants`, `VariantShapes`, `VariantPick`, `PartSource`, `UvOrientation`, `Tint`, `Pass`, `FaceShade`, `LightState`, `corners`, three constants of `pack` |
| `client` | each item above, and `Scratch`, `SectionMesh`, `Connectivity`, `Arena`, `SmoothLight` |

No user other than `client` names the mesher. `pack.rs` and `tint.rs` name each other.
`pack.rs` reads `SECTION_SIZE` of `lib.rs`.

### `model`

No pair of files makes a cycle. `ResourceSet` holds `BlockEntityModels` in a field, so
`resource_set.rs` names `block_entity_model.rs`. `block_entity_model.rs` names `bake_error.rs`.
`item_model_bake.rs` names no file of the block models.

| User | Items that it names |
|---|---|
| `entity_render` | `ResourceSet` |
| `item_icon` | the item model types, `Evaluator`, `ModelStackExt`, `SpriteAtlas` |
| `gui_item_icon`, `client_gui` | `DisplayContext`, `ItemModels`, `ItemModelContext`; `client_gui` also `ResourceSet` |
| `gui_primitives` | `SpriteRegistry`, `ItemModels`, `bake_all`, `ResourceSet` |
| `gui_render` | `atlas::rgba`, `ItemModels` |
| `client` | each item above, and `block_catalog::Catalog` |

Only `client` names the block catalog. The feature `test-support` gates four functions of
`resource_set.rs` and `vanilla_source.rs`. Five crates set it in a dev-dependency.

### `entity_model`

`entity_animation` names `BakedGeometry`, `BonePose` and `space`. `model` and `entity_render`
name the file types and the baked types. The files of the baked types name no file of the
reader.

### `entity_visual`

`lib.rs` exports each module with a glob. `render_inputs.rs` holds `RenderInputs` and
`FrameValues`. It also holds the functions `dimensions`, `eye_height` and `box_height`, which
read only `ClientEntity` and `SyncedData`.

| User | Items that it names |
|---|---|
| `client_world` | `ClientEntity`, `Motion`, `SyncedData`, `VariantId`, `UPSIDE_DOWN_NAMES`, `dimensions` |
| `client_control` | `ClientEntity`, `Motion`, `dimensions` |
| `client_gui` | `ClientEntity`, `Living`, `Motion`, `SyncedData`, `dimensions` |
| `engine_entity_visual` | the items above, and `tick_entity`, `ClientEntityTick`, `Equipment`, `PlayerPoseTicks`, `ServerTicking`, `Age`, `Placement` |
| `client_entity` | the items above, and `EntityLight`, `HostLight`, `SleepingBed`, `TickVelocity`, `PacketPath`, `eye_height` |
| `entity_render` | the items above, and `RenderInputs`, `FrameValues`, `RenderInputsQuery`, `EquippableAsset` |
| `gui_figure` | `EntityLight`, `HostLight`, `Living`, `Motion`, `Placement`, `SyncedData`; it also holds `entity_render` |

Placement does not close the crate. `HeadTurn`, `BodyTurn`, `Walk`, `TickVelocity` and
`PacketPath` each have an `impl` block, and one file holds each of them in a field only. Thus
determinations 17 and 21 of RFD 14 keep their files.

The table gives the names in the `use` lines. It does not give the path of a user through
another crate. The stand-alone trees of the nine users give that path:

| User | Its stand-alone tree also holds |
|---|---|
| `engine_entity_visual` | no other user |
| `client_world` | `engine_entity_visual` |
| `client_control`, `client_gui` | `client_world`, `engine_entity_visual` |
| `entity_library` | no other user |
| `entity_render` | `entity_library` |
| `client_entity` | `client_world`, `engine_entity_visual` |
| `gui_figure` | `client_world`, `engine_entity_visual`, `entity_library`, `entity_render` |
| `client` | each other user except `client_control` |

`client_world` takes `HostEntity` and `TickingArea` from `engine_entity_visual`. `client_gui`
takes `CameraMode` from it. Thus `client_world`, `client_control` and `client_gui` pay for each
item that `engine_entity_visual` names.

More facts of the files, read at commit `68ce534dc`:

- In production code, `tick.rs` is the only caller of `Interpolation::step`, `Walk::advance`,
  `Walk::stop`, `BodyTurn::follow`, `HeadTurn::step`, `follow_movement`, `target_speed`,
  `unwrap_towards` and the crate-private `target_factor`. One test of `client_entity` calls
  `Walk::advance` and `target_speed`.
- `body_turn.rs` is the only caller of `stay_within`. No crate outside names the module `angle`.
- `placement.rs`, `interpolation.rs` and `render_inputs.rs` call `alerp`.
- `synced_data.rs` names the alias `NameText` of `name_tag.rs`. Only `client` names `NameTag`
  and `name_text`.

### `entity_render`

12 files use no Bevy and no `wgpu`, and no file of this set names a file outside it. 9 more
files use Bevy but name no `bevy::render`, no `wgpu` and no item of `render`.

| User | Items that it names |
|---|---|
| `gui_figure` | `EntityViews`, `FigureView`, `FigureFrame`, `FramePosed`, `EntitySlotSystems` |
| `gui_render` | `FigureDraw`, `FigureTargets`, `FigureViewSystems` |
| `client` | `EntityRenderPlugin`, `EntityAssets`, `EntityClock`, `EntityViews`, `FramePosed`, `PlayerModel`, `PlayerSkin`, `RecordedClip`, `SkinImage`, `entity_passes`, `pose_from_name` |

`entity_gpu.rs`, `gpu_buffers.rs`, `gpu_layouts.rs`, `gpu_pipelines.rs`, `impostor_atlas.rs` and
`rig_view.rs` use `wgpu` and no Bevy type. But `entity_gpu.rs` names `figure_gpu.rs`,
`figure_targets.rs`, `figure_view.rs` and `counts_readback.rs`, which use Bevy. Five of the six
files name `render`, whose tree holds Bevy.

### `render`

`lib.rs` has 461 lines. It holds `TerrainPlugin`, `WorldPass`, `Budget`, `LightTint`, seven
settings that the render world extracts, and the list of embedded shaders.

`shader_layout.rs` (1090 lines) and `shader_layout_emit.rs` (1164 lines) are modules of
`#[cfg(test)]`. `shader_layout_emit.rs` names `render_path.rs`, `shared_types.rs` and
`words.rs`.

Each user other than `client` names the resource `Terrain`.

| User | What it reads from `Terrain` | Other items that it names |
|---|---|---|
| `entity_render` | the render path, the depth pyramid and its level count | `DeferredFrame`, `GBUFFER_FORMATS`, `FrameView`, `SIDE_PLANES`, `TerrainShade`, `Occlusion`, `DEPTH_COMPARE`, `WorldPass`, `PassTimestamps`, two WGSL texts |
| `gui_render` | the render path, the sprites | the panorama types, `Words`, `world_shader_defs`, `pipeline_descriptor`, `uniform_buffer` |
| `render_probe` | the draw arguments | `FrameCounts`, `DrawArgs`, `PassTimestamps`, `WorldPass` |
| `light_render` | nothing | `LightTint`, `Brightness`, `CameraOrigin`, `RenderPath`, `sky::ExtractedSky`, `uniform_buffer` |

`Terrain` holds the render path, the frame buffers, the bind groups, the sprites, the arenas,
the draw list and the cull state. `terrain.rs` names 15 files. `pipeline.rs` and `pass.rs` hold
the pipelines and the draw systems of the terrain, the lighting, the transparency and the
present pass together. The author gave the files to the seven parts of section "`render`" and
ran the script. Four pairs of parts name each other, and none of the ten pairs among the frame,
the deferred targets, the sky, the world text and the terrain has a witness.

## Proposal

### The crates

| Old crate | New crates | Entries | Layer and directory |
|---|---|---|---|
| `mesh` (25) | `mesh_format` | 9 | 7, `crates/render/mesh` (new) |
| | `mesh_block` | 8 | 7, `crates/render/mesh` |
| | `mesh` | 10 | 7, `crates/render/mesh` |
| `model` (26) | `resource_set` | 12 | 7, `crates/render/model` (new) |
| | `item_model` | 10 | 7, `crates/render/model` |
| | `block_model` | 6 | 7, `crates/render/model` |
| `entity_model` (20) | `entity_model` | 8 | 7, `crates/render/entity` |
| | `entity_geometry` | 13 | 7, `crates/render/entity` |
| `entity_visual` (21) | `entity_visual` | 15 | 4, `crates/rules/entity` |
| | `entity_visual_frame` | 6 | 4, `crates/rules/entity` |
| `entity_render` (39) | `entity_library` | 13 | 7, `crates/render/entity` |
| | `entity_view` | 11 | 7, `crates/render/entity` |
| | `entity_render` | 17, then see "The GPU part" | 7, `crates/render/entity` |
| `render` (53) | seven crates and the panorama, see "`render`" | not measured | 7, `crates/render/world` |

The entries include `lib.rs`. `crates/render` goes from 4 to 6 directories.
`crates/render/world` keeps `render`, `render_controller`, `render_probe` and gets six crates:
9 crates. `crates/render/entity` ends with 6 or 7 crates. `crates/rules/entity` ends with 8.

### `mesh`

**`mcrs_minecraft_mesh_format`.** The words of a packed quad, the draw kinds and the groups that
the mesher writes and the terrain pass reads.

- Files: `pack`, `pass`, `quad_format`, `draw_kind`, `group`, `face_shade`, `section_draw`,
  `tint`. The items `Draw`, `SECTION_SIZE`, `SECTION_VOLUME`, `GROUP_QUADS` and `face_normal`
  leave `lib.rs` of `mesh` and go to files of this crate by determination 22 of RFD 14.
- Dependencies: `bytemuck`, `core`, `mcrs_voxel`.
- Witness: `render` and `render_probe` build with this crate and with no other part.

**`mcrs_minecraft_mesh_block`.** The tables of a block state that a model baker fills and the
mesher reads, and the light of a vertex.

- Files: `block`, `cube_face`, `model_quad`, `state_variants`, `variant_pick`, `uv_orientation`,
  `smooth_light`.
- Dependencies: `mesh_format`, `glam`, `core`, `random`.
- Witness: `model` builds with this crate and without `mesh`.
- Two items become public: `AIR` and `face_direction` of `block.rs`.

**`mcrs_minecraft_mesh`.** The mesher of one section.

- Files: `lib`, `scratch`, `sweep`, `cube`, `fluid`, `model`, `connectivity`, `sloped`, `arena`,
  `pending_group`. 10 entries.
- Dependencies: the two crates above, `volume`, `mcrs_voxel`, `core`.

| Witness | Builds with | Builds without |
|---|---|---|
| `render`, `render_probe` | `mesh_format` | `mesh_block`, `mesh` |
| `model` | `mesh_block` | `mesh` |

After the cut, `render`, `light_render`, `entity_render` and each GUI crate stop paying for the
mesher and for `volume`.

### `model`

**`mcrs_minecraft_resource_set`.** The loaded resource pack: its files, the sprite atlas, the
colormaps and the geometry of the block entities.

- Files: `resource_set`, `vanilla_source`, `is_resource`, `atlas`, `anim`, `sprite_atlas`,
  `sprite_error`, `colormap`, `block_entity_model`, `block_entity_error`, `bake_error`.
- Witness: `entity_render` builds with this crate and without the two crates below.
- The feature `test-support` moves with its four functions and does not change. Open question 5
  asks about it.

**`mcrs_minecraft_item_model`.** The item model definition, its evaluation for a stack, and the
baked item models.

- Files: `item_model_asset`, `item_model_transform`, `item_model_context`, `item_model_eval`,
  `model_stack_ext`, `item_model_bake`, `item_model_generator`, `item_quad`, `model_id`.
- Witness: `item_icon` builds with this crate and without `block_model`.

**`mcrs_minecraft_block_model`.** The baked block models and the catalog of the block states.
It replaces the crate `model`, and the name `model` ends.

- Files: `lib`, `bake`, `block_build`, `block_catalog`, `block_state_key`, `catalog_failure`.
- Own dependencies: `mesh_block`, `voxel_shape`, `block_key`.

| Witness | Builds with | Builds without |
|---|---|---|
| `entity_render` | `resource_set` | `item_model`, `block_model` |
| `item_icon`, `gui_primitives`, `gui_render` | `item_model` | `block_model` |

The script found no private item that crosses a cut.

### `entity_model`

**`mcrs_minecraft_entity_model`** keeps the baked model and the GPU records.

- Files: `lib`, `baked_geometry`, `bone_pose`, `space`, `face`, `cuboid_records`,
  `explicit_face_record`, `gpu_record`.
- Witness: `entity_animation` builds with this crate and without `entity_geometry`.
  `render_controller` gets the same tree through `entity_animation`.

**`mcrs_minecraft_entity_geometry`.** The geometry file, its reader, and the bake step.

- Files: `bake`, `cube`, `diagnostic`, `format_version`, `geometry`, `geometry_error`,
  `geometry_file`, `geometry_file_bone`, `load_error`, `reader`, `resolve_parents`, `uv_rect`.
- Users: `resource_set` and `entity_library`.

No private item crosses the cut. `entity_animation` keeps `pack_file` as its own dependency, so
the cut spares it the reader and not a dependency.

### `entity_visual`

The cut is between the state that the tick advances and the values that a host reads to draw.

**`mcrs_minecraft_entity_visual`** keeps the state of an entity that a client tracks, and the
tick of that state.

- Files: `lib`, `body_turn`, `client_entity`, `equipment`, `head_turn`, `interpolation`,
  `living`, `motion`, `path`, `placement`, `player_pose_ticks`, `server_ticking`, `synced_data`,
  `tick`, `walk`.
- Entries: 14 files and `lib.rs`. The count is at the limit.
- Witnesses: `engine_entity_visual`, `client_world`, `client_control` and `client_gui`. The
  stand-alone tree of each one holds this crate and does not hold `entity_visual_frame`.
- No item becomes public. `target_factor` stays private to the crate.

**`mcrs_minecraft_entity_visual_frame`.** The values of one frame, and the state that only a
host that draws holds.

- Files: `lib`, `render_inputs`, `entity_light`, `sleeping_bed`, `tick_velocity`, `name_tag`.
- Entries: 5 files and `lib.rs`.
- Users: `client_entity`, `entity_library`, `entity_view`, `entity_render`, `gui_figure`,
  `client`.
- `bed_y_rotation` and its one caller are in this crate.
- The dependencies `item`, `item_key`, `registries` and `resource` stay in the lower crate. The
  cut spares the witnesses the code of the upper crate, and no dependency.

Four groups of items change their place. Changes 2 and 4 follow a rule of RFD 14. Changes 1
and 3 are rulings of the author of this design, and the maintainer accepted both. Each
test goes with the function that it reads: one test of `angle.rs` to `trig`, one to
`body_turn.rs`.

1. `dimensions`, `eye_height` and `box_height` leave `render_inputs.rs`, because four crates
   call them without a frame. They become methods of `ClientEntity` in `client_entity.rs`. The
   size is a property of the entity: each function reads the type of the entity and then its
   data. `ClientEntity` has the methods `type_data` and `update_interval` of the same kind. Six
   call sites change.
2. `stay_within` goes to `body_turn.rs` and `unwrap_towards` goes to `tick.rs`. One file calls
   each of them (determination 22 of RFD 14). Both become private.
3. `alerp` goes to `angle.rs` of `mcrs_minecraft_trig`, the crate of `wrap_degrees`. After the
   cut two crates call it, and it reads no type of an entity. `angle.rs` of `entity_visual`
   ends.
4. The alias `NameText` goes to `synced_data.rs`, the one file that names it (determination 9).
   `NameTag` and `name_text` go up with `name_tag.rs`.

`lib.rs` of `entity_visual` loses the glob exports of the five modules and the line
`pub mod angle`. No file of the lower crate names a file of the upper crate.

The count depends on the two rulings. With a file `dimensions.rs` or with `angle.rs` kept, the
lower crate has 16 entries or 17. Then step 4 does not close the finding, and the crate needs
the cut at the living animation of section "Options not chosen".

**Why the first plan did not fit.** The first text of this RFD put `tick`, `equipment`,
`player_pose_ticks` and `server_ticking` in the upper crate. An implementer built that plan. It
failed in three ways.

1. `shallow-module` reported the lower crate: it showed 33 of its 52 functions. The tick is the
   one caller of the step functions of the state. With the tick in another crate, each step
   function is a part of the interface, and the crate hides less than it shows.
2. The witnesses were false. `client_world`, `client_control` and `client_gui` hold
   `engine_entity_visual`, and that crate named `tick_entity`, `ServerTicking`, `PlayerPoseTicks`
   and `Equipment` of the upper crate. The first text read the `use` lines of each user. It did
   not read the stand-alone tree, which RFD 14 asks for.
3. `target_factor` became public for `tick.rs`. No production crate outside calls it.

One cause gives the three results: the plan cut the tick from the state that it advances. The
tick and its state are one deep part. The frame values are the part that the tick does not
need.

### `entity_render`

**`mcrs_minecraft_entity_library`.** The entity pack, the library of GPU records that it gives,
and the pose program. It uses no Bevy and no `wgpu`.

- Files: `entity_pack`, `repository_pack`, `entity_library`, `pose_program`, `records`,
  `impostor_frame`, `cpu_inputs`, `capacities`, `skin_image`, `frame_queries`, `variants`,
  `variant_source`. `build.rs` moves with `repository_pack.rs`.
- Criterion: step 3 of RFD 26. No file of the set uses Bevy or names a file outside the set.
  The entry point is `EntityPack` and `EntityLibrary`.
- Profile row: "Kernel caller", root crate `entity_library`, refuses `bevy*`, `wgpu` and `tokio`.
  The profile builds the records and the pose program of a pack as a library call.
- Three items become public: `CULL_VIEWS_SHIFT`, `VARIANT_REGISTRIES` and `Variants`.

**`mcrs_minecraft_entity_view`.** The main world side: the components of a drawn entity, the
slots, the skins, the views, and the systems that write the input records.

- Files: `entity_views`, `figure_view`, `frame_posed`, `entity_assets`, `entity_assets_build`,
  `player_skin`, `slot_upload`, `main_world`, `test_entity`. The set `EntitySlotSystems` leaves
  `plugin.rs` and goes to `slot_upload.rs`.
- The crate gets a plugin that adds its own systems. Thus the 13 private systems and types of
  `main_world.rs`, `player_skin.rs` and `slot_upload.rs` that `render_world.rs` and `plugin.rs`
  name today stay private, except the resources that the extract step reads.
- The plugin is in the file `entity_view_plugin.rs`, so the crate has 11 entries.
- The resource `EntityPasses` and the condition `entity_passes` go to `entity_view_plugin.rs`,
  and the plugin of `entity_render` inserts the resource.
- Witness: `gui_figure` builds with this crate and without `entity_render`. Its tree then holds
  no `wgpu`, no `bevy_render` and no `render`.
- Profile row: "Bot", root crate `entity_view`, refuses `wgpu`, `bevy_render`, `bevy_window` and
  `winit`. The row keeps the witness true.

**`mcrs_minecraft_entity_render`** keeps the GPU resources, the passes and the render plugin.

| Witness | Builds with | Builds without |
|---|---|---|
| the profile row "Kernel caller" | `entity_library` | `entity_view`, `entity_render` |
| `gui_figure` | `entity_library`, `entity_view` | `entity_render` |

### The GPU part of `entity_render`

After the two cuts, `entity_render` holds 16 files, `lib.rs` and `shaders/`. Placement moves
`HeightThreshold` into `render_world.rs`, its one user. The crate then has 17 entries. No
production crate takes one half of these files without the other half.

The cause is in the data. The GPU kernel (`entity_gpu.rs` and five more files) uses plain
`wgpu`, but it stores the figure targets, the figure view and the counts readback, which are
Bevy types. It also takes six constants and two WGSL texts from `render`.

The design: step 3 of RFD 26 after two changes.

1. The cut of `render` puts the constants and the WGSL texts in a crate without Bevy (see
   `render_layout` below).
2. `entity_gpu.rs` takes the figure targets and the readback buffer as plain `wgpu` values that
   its caller passes. The Bevy components stay in the files of the plugin.

Then the crates are:

- **`mcrs_minecraft_entity_gpu`**: `entity_gpu`, `gpu_buffers`, `gpu_layouts`, `gpu_pipelines`,
  `impostor_atlas`, `rig_view`, `draw_tables`, `draw_targets`, `frame_uniform`, and `shaders/`.
  11 entries. Its stand-alone tree holds `wgpu` and no `bevy_ecs`.
- **`mcrs_minecraft_entity_render`**: `counts_readback`, `figure_draw`, `figure_gpu`,
  `figure_targets`, `render_world`, `plugin`. 7 entries.

The witness is the layer rule of step 3: a host that draws with `wgpu` and without Bevy takes the
kernel. This part is a design and not a measurement. Open question 2 asks for the ruling.

### `render`

No cut of `render` has a witness today. The cause is the resource `Terrain`: it is the one door
to the render path, the view bind group, the sprites and the depth pyramid. Each other pass and
each other crate reads one of these four values through it. Thus each user pays for the arenas,
the cull pass and the draw list of the terrain.

The design has two stages. Stage A is a `refactor` change inside the crate. Stage B is the cut.

**Stage A: one resource for one truth.**

1. `Terrain` keeps the arenas, the draw list, the cull state and the terrain bind groups.
2. A new resource holds the render path, the camera uniform and the view bind group with its
   layout. `frame.rs` and `frame_view.rs` own it.
3. A new resource holds the depth pyramid. `hiz.rs` owns it.
4. `Sprites` becomes a resource of its own.
5. `pipeline.rs` and `pass.rs` split by pass. The pipelines and the draw systems of the lighting,
   the transparency, the depth display and the present pass go to files of those passes.
6. The items of `lib.rs` go to files: the settings, `WorldPass`, `Budget`, `LightTint`, and the
   plugin. The list of embedded shaders splits by the pass that owns each shader.
7. Each of the four users reads the new resources. `Terrain` loses the six methods that only
   pass these values on.

Stage A adds files to a crate that has a finding. It is an order of work: stage B follows it in
the same migration, and the line of the baseline does not change between them.

**Stage B: the parts.** The file lists are the lists that the script ran with today. Stage A
changes them, so the pull request of each part measures its own list.

| Crate | Holds | Files of today | Expected witness |
|---|---|---|---|
| `render_layout` | the GPU record types, their WGSL texts, the layout model | `shared_types`, `shared_wgsl`, `shader_layout`, `shader_layout_emit` | step 3: no Bevy in the tree; `entity_gpu` takes it |
| `render_frame` | the render path, the frame resource, the pass order, the settings, the attachments, the timestamps | `render_path`, `words`, `timestamps`, `descriptor`, `attachment`, `color_attachment`, `world_image`, `frame`, `frame_view`, `improved_transparency`, `stats`, `world_fog` | `light_render` builds with it and without each crate below except `render_sky` |
| `render_sprites` | the sprite atlas, its animation and its upload | `sprites`, `sprite_animations`, `texture`, `staging` | `gui_render` builds with it and without `render` |
| `render_deferred` | the G-buffer, the transparency targets, the depth pyramid, the lighting and present passes | `gbuffer`, `gbuffer_bindings`, `transparency_targets`, `transparency_bindings`, `present`, `reconstruct`, `fit_deferred_frame`, `hiz`, `hiz_bindings`, `show`, `show_bindings`, `views` | `entity_render` builds with it and without `render` |
| `render_sky` | the sky pass | `sky`, `sky_bindings` | `light_render` builds with it and without `render_deferred`, if stage A removes the edge to `CLOUD_IMAGE_FORMAT` |
| `render_world_text` | the world text and the name tags | `world_text`, `world_text_bindings`, `name_tag` | `entity_render` builds without it |
| `render` | the terrain pass | `arenas`, `binds`, `cull`, `cull_bindings`, `draws`, `layer`, `model_depth_bias`, `pass`, `pipeline`, `shaders`, `terrain`, `terrain_bindings`, `upload`, and `shaders/` | `render_probe` is its user |
| the panorama | the panorama pass | `panorama` | open question 3 |

Three facts need a check in stage B.

- `shader_layout.rs` and `shader_layout_emit.rs` are test modules today. In `render_layout`,
  the layout model is the source of the layout texts, so `shader_layout.rs` is production code
  there. `shader_layout_emit.rs` names `RenderPath` and `Words`. If these two types cannot move
  to a crate without Bevy, the emit file stays a test module of `render_frame`.
- `render_frame` has 12 files of today, `lib.rs`, and the files that stage A adds. It can pass
  15. Then the attachments and the timestamps are a candidate part, with `light_render` as the
  witness to check.
- A pair with no witness after stage A merges into one crate, if the count allows it. If the
  count does not allow it, the pair goes back to this RFD.

### The profile rows

Each row goes to `crates/profiles.json` in the pull request that makes its root crate.

| Profile | Root crate | Refuses | Purpose |
|---|---|---|---|
| Kernel caller | `entity_library` | `bevy*`, `wgpu`, `tokio` | the witness of step 3 |
| Bot | `entity_view` | `wgpu`, `bevy_render`, `bevy_window`, `winit` | keeps the witness `gui_figure` true |
| Kernel caller | `mesh` | `bevy*`, `wgpu`, `tokio` | keeps the fact of today true |
| Model and structure viewer | `block_model` | `mcrs_minecraft_network`, `tokio`, `wgpu` | keeps the fact of today true; `wgpu` needs open question 1 |

No cut of this RFD passes only by a profile, except `entity_library`. The rows of `mesh` and
`block_model` are guards.

### The texts that change

- The root `Cargo.toml`: the workspace dependencies. Each step changes it.
- `.deslop-please.allow`: one line ends in each step that closes a crate.
- `docs/crates.md`: the new crates replace the six lines.
- `.agents/rules/rendering.md`: the `paths` header. `AGENTS.md`: the table of rules.
- `docs/player-render.md` and `docs/entity-render.md`: the crate map of the entity renderer.
- The eight pages of `docs-site` of section "Other facts".

## Migration

Each step is one pull request of the type `refactor` and one job of one implementer. No step
changes behaviour. Each user changes its `use` lines in the same step. No step leaves a
re-export of a moved item. Each step changes the root `Cargo.toml`, `docs/crates.md` and
`.deslop-please.allow`, so two steps do not merge at the same time.

The order is from the crate with the most crates above it. Steps 1 to 4 are hubs and run alone.

| Step | Crates | Moves | Entries before, after | Witness pairs to check | Conflicts with |
|---|---|---|---|---|---|
| 1 | `mesh`, new `mesh_format`; new directory `crates/render/mesh` | 8 files and 5 items of `lib.rs`; `use` lines of `render`, `render_probe`, `entity_render`, `model`, `client` | `mesh` 25, 17; `mesh_format` 9 | `render`, `render_probe` hold `mesh_format` and not `mesh` | 2, 5, 7, 9 |
| 2 | `mesh`, new `mesh_block` | 7 files; `use` lines of `model`, `client` | `mesh` 17, 10; `mesh_block` 8 | `model` holds `mesh_block` and not `mesh` | 1, 5, 7 |
| 3 | `entity_model`, new `entity_geometry` | 12 files; `use` lines of `model`, `entity_render` | `entity_model` 20, 8; `entity_geometry` 13 | `entity_animation` holds `entity_model` and not `entity_geometry` | 5, 12 |
| 4 | `entity_visual`, new `entity_visual_frame`, `trig` | 5 files go up; `angle.rs` ends: `alerp` to `trig`, 2 functions to their caller files; 3 functions of `render_inputs.rs` become methods in `client_entity.rs`; `NameText` to `synced_data.rs`; `use` lines of 9 crates; 3 pages of `docs-site` | `entity_visual` 21, 15; `entity_visual_frame` 6; `trig` 6, 6 | `engine_entity_visual`, `client_world`, `client_control`, `client_gui` hold `entity_visual` and not the frame crate, each in its stand-alone tree | 12, 13 |
| 5 | `model`, new `resource_set`; new directory `crates/render/model` | 11 files; the feature `test-support`; `use` lines of 9 crates | `model` 26, 15; `resource_set` 12 | `entity_render` holds `resource_set` and not `model` | 1, 2, 3, 6, 7 |
| 6 | `model`, new `item_model` | 9 files; `use` lines of 6 crates | `model` 15, 6; `item_model` 10 | `item_icon` holds `item_model` and not `model` | 5, 7 |
| 7 | `model` becomes `block_model` | the crate moves and gets its name; `use` lines of `client`; the profile row | 6 | the profile check | 5, 6 |
| 8 | `render` | stage A | 53, more | none; the tests of `render`, `entity_render`, `gui_render`, `light_render`, `render_probe` | 1, 9, 10, 11 |
| 9 | `render`, new `render_layout`, `render_frame` | the files of the table, measured again | measured in the step | `light_render` holds `render_frame` and not `render` | 8, 10, 11 |
| 10 | `render`, new `render_sprites`, `render_deferred` | the same | the same | `gui_render`, `entity_render` do not hold `render` | 8, 9, 11, 14 |
| 11 | `render`, new `render_sky`, `render_world_text`, the panorama | the same; `render` ends at 15 or less | the same | `entity_render` holds neither | 8, 9, 10 |
| 12 | `entity_render`, new `entity_library` | 12 files and `build.rs`; the profile row | `entity_render` 39, 27; `entity_library` 13 | the profile check | 3, 4, 13 |
| 13 | `entity_render`, new `entity_view` | 9 files and `EntitySlotSystems`; the new plugin in `entity_view_plugin.rs`; `EntityPasses` and `entity_passes` to that file; `use` lines of `gui_figure`, `client`; the profile row | `entity_render` 27, 18; `entity_view` 11 | `gui_figure` holds `entity_view` and not `entity_render`, `render` or `wgpu` | 4, 12, 14 |
| 14 | `entity_render`, new `entity_gpu` | placement of `HeightThreshold`; the two changes of section "The GPU part"; 9 files and `shaders/` | `entity_render` 18, 7; `entity_gpu` 11 | the stand-alone tree of `entity_gpu` holds no `bevy_ecs` | 10, 13 |

Steps 3 and 4 touch no file of steps 1 and 2 except the three shared texts. Steps 12 and 13 can
run before step 8. Step 14 waits for step 9, because it needs `render_layout`. A pull request
that changes `render`, `mesh`, `block_model` or a crate `*client*` needs a run of the skill
`run-client` before it merges.

The last step of each crate changes the texts of section "The texts that change" for that
crate. The checks of each step:

- `cargo nextest run -p <crate>` for each crate that the step touches;
- `deslop-please --lang rust --allow .deslop-please.allow` reports no new finding, with
  `shallow-module` and `module-cycle`;
- `ls <crate>/src | wc -l` gives at most 15 for each new crate;
- the command of RFD 14 for each pair of the step;
- the profile check of `xtask` for a step with a profile row.

## Options not chosen

- **The mesher in `crates/rules`.** `mesh` uses no Bevy, so the layer rule permits the move.
  `AGENTS.md` puts meshing in layer 7. The crate boundaries are the same for both places. Open
  question 1 asks about it.
- **`panorama.rs` in `gui_render`, as RFD 26 says.** `gui_render` has 16 entries by `ls`.
- **One crate for `tick.rs` and one for `render_inputs.rs`.** Each is a crate of one file.
- **`render_inputs.rs` in `entity_render`.** RFD 26 refuses the move of a property of a type
  into the crate of its user. `client_entity` also reads `RenderInputs` in its tests.
- **A cut of `entity_visual` at the interpolation model or at the living animation.** No
  production crate takes one of them without the other files. `client_world` and
  `client_control` name no item of the living animation, but they hold the tick through
  `engine_entity_visual`. Such a cut needs a cut of `engine_entity_visual` first: the markers,
  the camera mode and the ticking area below, the tick plugin above. The cut at the frame
  values needs no change of the engine crate, so this RFD does not ask for it.
- **The tick in the upper crate of `entity_visual`.** Section "`entity_visual`" of the proposal
  gives the three results of that plan.
- **`angle.rs` moved to `trig` with its three functions.** `shallow-module` then reports `trig`:
  it shows 10 of its 15 functions and 9 things. With `alerp` only, `trig` has no finding.
- **A new file `dimensions.rs`, or `angle.rs` kept for `alerp`.** The first is a file of three
  free functions that read one type. The second is a file of one function that two crates
  call. The proposal gives each function an owner. Each of the two files also puts the crate
  above the limit.
- **A crate for `ServerTicking`.** It is not a state of one entity, and four crates read it.
  No production crate takes it without `entity_visual`, so the cut has no witness.
- **The figure view as a crate above `entity_render`.** `entity_gpu.rs`, `gpu_pipelines.rs` and
  `render_world.rs` name the figure types. `client` holds `gui_render`, so no crate builds
  without the figure view.
- **The sprite atlas apart from the resource set.** No crate takes the resource set without the
  atlas except `entity_render`, and it also builds without the item models. The count does not
  need the cut.
- **A cut of `render` without stage A.** The script found four pairs of parts that name each
  other, and no witness.
- **A feature in place of a crate, a module directory, a merge of two files, `shaders/` moved
  out of `src/` to lower a count.** RFD 26 refuses each of them.

## Open questions

1. **The profile "Online world map".** Its row refuses each crate of layer 5 and higher, and
   `mesh` is in layer 7. Two fixes exist: change the row to "layers 5, 6 and 8, `wgpu`,
   `bevy_render`", or move the three mesh crates to `crates/rules`. Which one? RFD 2 also names
   a skin viewer, and the table of RFD 26 has no row for it. Does it get a row that refuses
   `network` and `tokio`?
2. **The GPU kernel of the entity renderer without Bevy.** Is step 3 of RFD 26 the right
   criterion for step 14, with the two changes of section "The GPU part"? Without it,
   `entity_render` keeps 17 entries and has no cut.
3. **The panorama.** It is one file of 436 lines with a plugin. Does it become a crate in
   `crates/render/gui`, or does it wait for room in `gui_render`?
4. **The names.** `mesh_block`, `resource_set`, `block_model`, `entity_geometry`,
   `entity_visual_frame`, `entity_view`, `entity_gpu` and the six `render_*` names are proposed.
   A crate `resource_pack` exists in layer 4, and `resource_set` is near to it.
5. **The feature `test-support` of `model`.** It gates four functions that only tests call. Does
   it move to `resource_set` without a change, or do the functions go to a fixtures crate in
   `tools/`, as determination 19 of RFD 14 says for a fixture?

## What is not measured

- The lints `shallow-module` and `module-cycle` did not run on a scratch tree of the new crates.
  `mesh_format` and `render_frame` are vocabularies, so `shallow-module` can report them. Each
  step runs the lint; a finding sends the part back to this RFD.
- Step 4 is measured. `deslop-please` reports no finding for `entity_visual`,
  `entity_visual_frame` and `trig`. The lint baseline loses one line and gets none.
- The stand-alone tree of a new crate does not exist before the cut. The costs that a witness
  stops paying come from the `use` lines of the files.
- `variant_source.rs` of `entity_library` names `registries` and `game_registries`. The author
  did not read the tree of `game_registries` for Bevy.
- Each count and each witness of `render` after stage A.
- The tests, the benches and the examples of each crate: which module moves to which crate.

## What would reopen this

- A lint finding on one of the new crates.
- A new file in `entity_visual`. The crate has 15 entries. The next part to leave is the cut at
  the living animation, after a cut of `engine_entity_visual`.
- A new public function in `trig`. The crate has no finding with `alerp` and has one with two
  more functions.
- A new name of `entity_visual_frame` in `engine_entity_visual` or in `client_world`. Then no
  witness of step 4 is left.
- A dependency from `item_icon` to the block models, from `entity_animation` to the geometry
  reader, or from `client_world` to the frame crate. The pair then has no witness.
- A path from `gui_figure` to `wgpu` that does not go through `entity_render`.
- Stage A of `render` leaves a pair of parts without a witness and above the count.

## Objections

The review pass of RFD 1 did not run. No objection is recorded.

## References

- RFD 1: Requests for Discussion. `docs/rfd/0001-requests-for-discussion.md`.
- RFD 2: Mission, principles and values. `docs/rfd/0002-mission-principles-values.md`.
- RFD 14: The crate rule and the sub-group directories of a layer.
  `docs/rfd/0014-crate-rule-and-layer-groups.md`.
- RFD 26: The cut criteria for a crate that has no witness.
  `docs/rfd/0026-crate-cut-criteria.md`.
- RFD 27: Cut the physics kernel into eight crates. `docs/rfd/0027-physics-cut.md`.
- `AGENTS.md`, sections "Layers", "ECS" and "Crossing a boundary".
- `.agents/rules/rendering.md`, `docs/player-render.md`, `docs/entity-render.md`.

## Status

2026-12-09: first text. The author measured the facts at commit `a8f72dfd5`. No determination
exists. Five questions are open.

2026-12-09: step 4 has a new design. An implementer built the first plan, and the lint and the
stand-alone trees refused it. The maintainer delegated the ruling to the author of the new
design. The cut is now between the tick with its state and the frame values. The author built
the new plan in a work tree over commit `68ce534dc`; it is not a commit. There `cargo check
--workspace --all-targets` passes, and `cargo run -p xtask -- lint-baseline` removes the line
of `entity_visual` and adds no line.

2026-12-09: the maintainer accepted the two rulings of step 4.

- `dimensions`, `eye_height` and `box_height` are methods of `ClientEntity`.
- `alerp` is a function of `mcrs_minecraft_trig`.
