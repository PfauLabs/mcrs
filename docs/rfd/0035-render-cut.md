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

RFD 81 supersedes each statement here about the tint map, `create_tints`, `stage_tint_square` and
`tint_size`: the mesher computes the tint, and `render_sprites` holds no tint map.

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
| | `entity_gpu` | 15 | 7, `crates/render/entity` |
| | `entity_render` | 4 | 7, `crates/render/entity` |
| `render` (53) | `render_format` | 6 | 7, `crates/render/world` |
| | `render_frame` | 15 | 7, `crates/render/world` |
| | `render_layout` | 4 | 7, `crates/render/world` |
| | `render_deferred` | 14 | 7, `crates/render/world` |
| | `render_sprites` | 8 | 7, `crates/render/world` |
| | `render_terrain` | 15 | 7, `crates/render/world` |
| | `render` | 15 | 7, `crates/render/world` |
| | `render_panorama` | 3 | 7, `crates/render/gui` |
| | `render_fixtures` | 3 | none, `tools/fixtures`; not a part |

The entries include `lib.rs`. `crates/render` goes from 4 to 6 directories.
`crates/render/world` keeps `render`, `render_controller`, `render_probe` and gets six crates:
9 crates. `crates/render/entity` ends with 7 crates, and `crates/render/gui` with 9.
`crates/rules/entity` ends with 8. `render_fixtures` holds the WESL resolver and the test device
of the render tests; section "`render`" gives it.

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

After the two cuts, `entity_render` holds 16 files, `lib.rs` and `shaders/`: 18 entries. No
production crate takes one half of these files without the other half. The cut is step 3 of
RFD 26, the layer test.

**The criterion is correct.** The author read the files at commit `8b37db707`. No file of the
render crates changed up to commit `3c895b1f8`, where the author made the trees.

- 12 files name no item of Bevy except one derive, one `log` macro and the glam types of
  `bevy::prelude`: `entity_gpu`, `gpu_buffers`, `gpu_layouts`, `gpu_pipelines`, `impostor_atlas`,
  `rig_view`, `draw_tables`, `draw_targets`, `frame_uniform`, `figure_gpu`, `figure_targets`,
  `counts_readback`. `height_threshold` names no dependency.
- No file of `tests/`, `benches/` and `examples/` names `bevy`. The tests, the bench and the
  example `stress_field` make an `EntityGpu` from a `wgpu::Device`. Thus hosts without Bevy
  exist in the repository today.
- The first plan of step 14 took 9 files. It failed, because `entity_gpu.rs` names `figure_gpu`,
  `figure_targets` and `counts_readback`, and because the trees of `render` and `entity_view`
  hold `bevy_ecs`.

**What the kernel takes.** The kernel names no item of `render`, `entity_view` and
`entity_render`. Each input is a plain value or a type of a crate without Bevy.

| Input of today | The kernel takes | Its owner |
|---|---|---|
| `Terrain` in `encode_compute` and `encode_rigs` | `pyramid: Option<&wgpu::BindGroup>` | the caller passes the bind group of `Hiz` (see "`render`") |
| `hiz_bindings::depth_pyramid` in `gpu_layouts.rs` | `depth_pyramid::PYRAMID` and `depth_pyramid::ENTRY`, a `wgpu::BindGroupLayoutEntry` | `render_format` |
| `GBUFFER_ENCODE_WGSL`, `VISIBILITY_WGSL` | the same two constants | `render_format` |
| `FrameView`, `SIDE_PLANES` | the same two items; `FrameView` is a plain struct with no derive of Bevy | `render_format` |
| `SlotUpload`, a resource | `SlotRecords<'_>`, a struct of borrowed slices, and `RecordRange<T>` | `entity_library` |
| `FigureFrame` | two values: `clip_from_figure: Mat4` and `lights: [Vec3; 2]` | `FigureFrame` stays in `entity_view` |
| `EntityViews::WORLD`, `EntityViews::FIGURE` | the constants `VIEW_WORLD` and `VIEW_FIGURE` | `entity_library`, beside `CULL_VIEWS_SHIFT` |
| `FigureTargets`, a resource | `FigureTargets`, the same struct without the derive | the kernel |
| `bevy::log::warn` in the map callback | a failed stage; `take_counts` returns `CountsTaken`, the counts of the good stages and the list of `CountsReadFailed` of the failed ones | the kernel |
| `Mat4`, `Vec3` of `bevy::prelude` | the same types of `glam` | `glam` |

The Bevy side fills each input.

- `SlotUpload` stays a resource of `entity_view`. It gets the method `records`, which lends a
  `SlotRecords`. `entity_view` builds each constant of `EntityViews` from `VIEW_WORLD` and
  `VIEW_FIGURE`.
- `render_world.rs` reads the resources `Hiz`, `PyramidLevels`, `Lightmap` and `WorldFrameView`.
  It passes the bind group, the level count, the lightmap view and the frame view to the kernel.
- `entity_render` gets the resource `FigureSurface(pub FigureTargets)` in `render_world.rs`.
  `gui_render` inserts it. Thus `gui_render` gets a direct dependency on `entity_gpu`.
- `render_world.rs` writes one log line for each `CountsReadFailed` of `CountsTaken`.

**The crates.**

- **`mcrs_minecraft_entity_gpu`**: the 12 files above, `height_threshold`, `lib.rs` and
  `shaders/`. 15 entries. The example `stress_field` and `render_world.rs` call
  `HeightThreshold`, so it does not move into one of them. The directories `tests/`, `benches/`
  and `examples/` move with the kernel, because each file there reads the kernel.
- **`mcrs_minecraft_entity_render`**: `figure_draw`, `plugin`, `render_world`, `lib.rs`. 4
  entries.

The dependencies of the kernel are `wgpu`, `bytemuck`, `glam`, `core`, `mesh_format`,
`entity_library`, `entity_model`, `molang_gpu` and `render_format`. The stand-alone tree of each
of the five workspace crates of today holds no crate of Bevy and no `wgpu`. A scratch crate with
these dependencies has a stand-alone tree of 153 crates, with `wgpu` and with no crate of Bevy.
The tree of `entity_library` has 124 crates there, with no crate of Bevy and no `wgpu`.

The witness is the layer rule of step 3, and the profile row "Kernel caller" keeps it true. The
dev-dependencies of the kernel hold `entity_view`, for `SlotArena` in the tests, and
`entity_visual`, for one constant. A dev-dependency does not count (determination 8 of RFD 14),
and it makes no cycle, because `entity_view` does not depend on the kernel.

### `render`

No cut of `render` has a witness today. The author read three causes in the files at commit
`8b37db707`.

1. **`Terrain` is one door to five values.** Each other pass and each other crate reads the
   render path, the sprites, the lightmap, the depth pyramid or the draw arguments through it.
   Thus each user pays for the arenas, the cull pass and the draw list of the terrain.
2. **`ExtractedSky` is one door to three light colours.** The lightmap and `light_render` read
   only `ambient`, `sky_light` and `block_light` of its record. Thus both pay for the sky pass.
3. **One generator writes 24 files.** `shader_layout_emit.rs` is a test. It writes
   `shared_types.rs`, the 8 files `*_bindings.rs` and 15 files of `shaders/include/`. A move of
   one of these files to another crate is undone by the generator. The 8 files of bindings name
   `Words`, `RenderPath` and types of `bevy::render`, so they cannot go to a crate without Bevy.

The script of section "The commands" gave each file to a part and each split item to a part.
It found 9 edges that go up: `terrain` to `ExtractedSky` and to `Shaders`, `show` to `Terrain`,
`sprites` to `create_lightmap`, `sprites` and `texture` to `Budget`, the struct `Frame` to
`PARAMS_STRIDE` and to `CAMERA_SIZE`, and `frame_view` to `CameraOrigin`. Stage A removes the
first six and the last. The struct `Frame` goes to `binds.rs`, the one file that takes it.

**Stage A: one resource for one truth.** Stage A is step 8, a `refactor` change inside the
crate.

1. `Sprites` becomes a resource. It holds the atlases, the tint map, the sprite table and the
   animations. `Sprites::new` and `create_tints` take the tint size, not `Budget`.
2. `Lightmap` is a new resource in `lightmap.rs`. It holds the texture, the view and the
   sampler. The file gets the lightmap functions of `texture.rs` and the system `write_lightmap`.
3. `WorldLight` is a new resource in `world_light.rs`: the three light colours. One system of
   `sky.rs` writes it from `ExtractedSky` with `set_if_neq`. The lightmap and `light_render`
   read it. It is a materialized projection with one writer; the reason is the crate boundary.
4. `Hiz` becomes a resource and leaves `Cull`. One system of `hiz.rs` makes it on the full
   path, and one system fits it to the view depth in `WorldPass::Upload`. The cull pass and the
   depth display read it. `DepthSource::Pyramid` takes `&Hiz`.
5. `PyramidLevels(u32)` is a new resource in `pyramid_levels.rs`: the count of levels that a
   pass can test against in this frame, or 0. One system of `terrain.rs` writes it from
   `Terrain::second_pass`. `entity_render` reads it in place of `depth_pyramid_levels`. The
   system runs in the pass schedule, after `WorldPass::Upload` and before `WorldPass::Cull`.
   There `Terrain` has the state that each reader of today sees.
6. The handles of `shaders.rs` leave `Terrain` and go to `pipeline.rs`, the one file that reads
   them. `shaders.rs` ends.
7. `FrameView::new` takes the camera section and the camera offset as two values. It makes the
   five side planes with `glam`, in the order and with the normal length of today.
8. `DeferredFrame::gbuffer_pass` goes from `pass.rs` to `gbuffer.rs`.
9. `Terrain` loses `path`, the field `sprites`, `bind_depth_pyramid`,
   `bind_depth_pyramid_render` and `depth_pyramid_levels`. Each user reads `Res<RenderPath>` and
   the new resources. `Terrain` keeps the four accessors of its layouts and bind groups, which
   the lighting pass reads, and `draw_args`, which `render_probe` reads.

Stage A adds 3 files and ends 1: 53 entries, then 55. It is an order of work: the cuts follow
it in the same migration, and the line of the baseline does not change before the last cut.

**Stage B: the parts.** Each part is a crate with its own plugin. A cut step moves the files of
its part and splits `lib.rs`, `frame.rs` and `pass.rs` only for the items of that part.

| Crate | Holds | Files | Entries |
|---|---|---|---|
| `render_format` | what a pass without Bevy shares with the world frame | `frame_view` (the plain struct), `shared_wgsl`, `depth_pyramid`, `world_targets` (`GBUFFER_FORMATS`, `WORLD_IMAGE_FORMAT`, `CLOUD_IMAGE_FORMAT`, `DEPTH_COMPARE`), `shaders/` (2 texts) | 6 |
| `render_frame` | the facts of one frame that two or more crates read | `render_path`, `timestamps`, `descriptor`, `camera_origin`, `world_frame_view`, `uniform`, `world_pass`, `light_tint`, `brightness`, `world_light`, `terrain_shade`, `improved_transparency`, `render_frame_plugin`, `shaders/` (`finish.wesl`) | 15 |
| `render_layout` | the generated records and the shader library: what crosses between a shader and the Rust code that writes its buffers | `shared_types`, `render_layout_plugin`, `shaders/` (`include/`) | 4 |
| `render_deferred` | the targets of the deferred frame, the depth pyramid, the lightmap | `gbuffer`, `transparency_targets`, `attachment`, `color_attachment`, `hiz`, `pyramid_levels`, `lightmap`, `reconstruct`, `gbuffer_bindings`, `transparency_bindings`, `hiz_bindings`, `render_deferred_plugin`, `shaders/` (`hiz.wesl`) | 14 |
| `render_sprites` | the sprite atlases, the tint map, the animations, the word array and the upload staging | `sprites`, `sprite_animations`, `texture`, `sprite_upload`, `words`, `staging`, `render_sprites_plugin` | 8 |
| `render_panorama` | the panorama pass | `panorama`, `shaders/` | 3 |
| `render_terrain` | the terrain store: the arenas, the uploads, the cull pass, the draw list | `arenas`, `binds`, `cull`, `draws`, `layer`, `terrain`, `upload`, `stats`, `budget`, `draw_mask`, `terrain_bindings`, `cull_bindings`, `terrain_store_plugin`, `shaders/` (`cull.wesl`) | 15 |
| `render` | the passes that draw the terrain: G-buffer, lighting, forward, present, sky, world text, the depth display; the fit of the deferred frame | `pipeline`, `pass`, `present`, `views`, `sky`, `world_text`, `name_tag`, `show`, `fit_deferred_frame`, `sky_bindings`, `world_text_bindings`, `show_bindings`, `terrain_plugin`, `shaders/` | 15 |

The entries include `lib.rs`. `render_panorama` is in `crates/render/gui`; each other crate is
in `crates/render/world`.

The placement of the items that leave a split file:

- `lib.rs`: `WorldPass`, `LightTint` and `Brightness` go to files of `render_frame`.
  `DEPTH_COMPARE` goes to `world_targets.rs`. `SpriteUpload`, `AtlasUpdate`, `Animation` and
  `STILL` go to `sprite_upload.rs`. `Budget`, the four `*_BYTES` constants and `TerrainBudget`
  go to `budget.rs`. `DrawMask` goes to `draw_mask.rs`. `Occlusion`, `QuadCull` and
  `RenderDistance` go to `terrain.rs`, the one file that takes them. `PinnedTick` goes to
  `sprite_animations.rs`. `TerrainPlugin` and the test of `WorldPass` go to their files.
- `frame.rs` ends: `CameraOrigin` and `clip_from_relative` go to `camera_origin.rs`,
  `TerrainShade` to `terrain_shade.rs`, `uniform` to `uniform.rs`, `Frame` to `binds.rs`.
- `frame_view.rs`: the resource of `render_frame` is `WorldFrameView(pub FrameView)`. Its file
  holds the system `write_frame_view` and the set that `world_text` and `name_tag` order after.
- `pass.rs`: `upload_frame` goes to `upload.rs`; `cull_frame` and `build_occlusion` go to
  `cull.rs`; `draw_layer_group` goes to `terrain.rs`, because it reads four private fields of
  `Terrain`. The draw systems of the passes stay in `pass.rs`.
- `pipeline.rs`: `world_shader_defs` goes to `words.rs`. The file is not split more.
- `layer.rs`: `blend` goes to `pipeline.rs`, its one caller. `model_depth_bias.rs` ends:
  the constant goes to `cull.rs` and the function to `pipeline.rs`.
- `world_image.rs` ends: the function goes to `gbuffer.rs`, its one caller. `world_fog.rs` ends:
  `WorldFog` goes to `terrain.rs`. `stats.rs` moves whole; `FrameCounts` stays in it.
- `terrain.rs`: `init_terrain` makes only `Terrain`. `init_sprites` goes to `sprites.rs`,
  `init_staging` to `staging.rs`, and `init_lightmap` to `lightmap.rs`. `RenderDeferredPlugin`
  inserts `PyramidLevels` with `init_resource`. `write_animation_frames` goes to `sprites.rs`,
  because it reads `animations`, a field of `Sprites` that is not public. In
  `sprite_animations.rs` it makes a module cycle with `sprites.rs`. Thus `Sprites::new`, `Staging::new` and `Lightmap::new` stay inside their crates.
- `fit_deferred_frame.rs` stays in `render`. It reads `DeferredPipelines` of `pipeline.rs`, and
  `pipeline.rs` stays in `render`. In `render_deferred`, the file needs an edge from
  `render_deferred` to `render`, and the layer order forbids that edge.

**The plugins.** Each crate adds its own systems, resources and shaders in its own plugin.
`render_frame_plugin` inserts `RenderPath`, configures the order of `WorldPass`, and registers
the extract of `CameraOrigin`, `TerrainShade`, `Brightness` and `ImprovedTransparency`. It also
embeds `finish.wesl`, and it registers the two texts of `render_format` with `Shader::from_wesl`,
under the module path of that crate. `render_layout_plugin` embeds the shader library. Each
plugin whose shaders import the library adds `RenderLayoutPlugin` when it is not added:
`TerrainPlugin`, `RenderDeferredPlugin`, `LightVolumeRenderPlugin` and `GuiItemsPlugin`.

`RenderDeferredPlugin` embeds `hiz.wesl` and inserts `PyramidLevels`. In `RenderStartup` it adds
`init_lightmap` and `init_hiz`. In `Render` it adds `write_lightmap` and
`write_lighting_uniform`. In `Core3d` it adds `fit_hiz`.

`SpriteBudget { tint_size, upload }` is a type of `render_sprites`, in `sprites.rs`. `Budget`
holds it as one field, `sprites`, in place of the two fields of today.
`RenderSpritesPlugin` has one field, a `SpriteBudget`, and inserts it into the render app as a
resource. No system writes it. In `RenderStartup` the plugin adds `init_sprites` and
`init_staging`. In `Render` it adds `write_animation_frames` and `recall_staging`. It also
registers the extract of `PinnedTick`.

`init_terrain` reads `Sprites` and `Lightmap` as resources. Section "The order between crates"
gives its two edges. `TerrainPlugin` adds each lower plugin that is not added. It gives the
`SpriteBudget` of its budget to `RenderSpritesPlugin`. Each of the two new plugins
adds `RenderFramePlugin` when it is not added, because its systems read `RenderPath`. Thus the
client adds `TerrainPlugin`, `SkyRenderPlugin` and `PanoramaPlugin`, as today. `PanoramaPlugin`
adds `render_frame_plugin`, because the panorama can run without the terrain.

**The order between crates.** Each order edge that crosses a crate has a named set. A set goes
to the lowest crate that orders against it. If no orderer sits below each other orderer, the set
goes to the lowest crate that each orderer depends on directly. An edge inside one crate has no
set.

| Writer | Reader that runs after it | The set and its crate |
|---|---|---|
| the system of `sky.rs` that writes `WorldLight` (`render`) | `write_lightmap` (`render_deferred`), the volume write of `light_render` | a set in `world_light.rs` of `render_frame`; the writer is in it |
| `write_frame_view` (`render_frame`) | `write_camera` (`render_terrain`), the prepare systems of `world_text` and `name_tag` (`render`) | a set in `world_frame_view.rs` of `render_frame` |
| `fit_deferred_frame` (`render`), in `RenderSystems::PrepareBindGroups` | `write_lighting_uniform` (`render_deferred`) | `DeferredFrameSystems` in `gbuffer.rs` of `render_deferred`; the writer is in it |
| the system that fits `Hiz`, the system that writes `PyramidLevels` | the cull pass, the passes of `entity_render` | `WorldPass` of `render_frame`, as today |
| `init_sprites` (`render_sprites`), in `RenderStartup` | `init_terrain` (`render`; `render_terrain` after step 15) | `SpritesSystems` in `sprites.rs` of `render_sprites`; the writer is in it |
| `init_lightmap` (`render_deferred`), in `RenderStartup` | `init_terrain` (`render`; `render_terrain` after step 15) | `LightmapSystems` in `lightmap.rs` of `render_deferred`; the writer is in it |

The writers insert their resources with `Commands`. Bevy adds a sync point between a writer and
each system that it orders after the writer, because `RenderStartup` and `Render` keep the
default `auto_insert_apply_deferred`. `Staging`, `Hiz` and `PyramidLevels` have no reader in
`RenderStartup`, so they need no set there.

**The items that become public.** A cut makes an item of one crate a name of two crates. Each
item below is `pub` after its step, and each has a reader in a production crate above.

| Crate | Items | Reader |
|---|---|---|
| `render_layout` | the records `AnimationFrame`, `Reconstruction`, `TextFrame`; the `_pad_` fields of each record that has them, because `render` makes these records with a struct literal or `..default()`, and both need each field visible; the size constants and `SECTION_BYTES`; `DrawArgRow::byte_len` | `render` in step 10; then `render_sprites`, `render_deferred`, `render_terrain`, `render` |
| `render_frame` | `RenderPath::shader_def`, `descriptor` | each crate that makes a pipeline |
| `render_deferred` | `color_attachment`, `loaded`, `nearest_sampler`; the fields, `new`, `fit`, `gbuffer_pass`, `gbuffer_layout` and `present_layout` of `DeferredFrame`; `TransparencyTargets` with its fields, `layout` and `gbuffer_layout`; `Hiz` with `levels`, `bind`, `bind_render`, `build` and `pyramid_layout`; `Lightmap`, `PyramidLevels`; `DeferredFrameSystems`, `LightmapSystems`, `RenderDeferredPlugin` | `render`, `render_terrain`, `entity_render` |
| `render_sprites` | the fields and `update` of `Sprites`; `stage_tint_square`; the methods of `Words` that are `pub(super)` today, `HEADROOM`, `Staged`, `TexelStaging`, `Staging` and its fields; `SpritesSystems`, `SpriteBudget`, `RenderSpritesPlugin` | `render_terrain`, `render`, `gui_render` |
| `render_terrain` | `MODEL_DEPTH_BIAS`; the accessors of `Terrain` | `render` |

`terrain_descriptor` takes the layouts through the accessors of `Terrain`. Thus `Bindings`
stays private. No item becomes public only for a test.

**The generator.** The generator is in `render_layout`. It writes the records and the shader
library of `render_layout`, and the binding file of each bind group into the crate of the pass
that binds the group.

- `shader_layout.rs` and `shader_layout_emit.rs` are test modules. They leave `src/` and go to
  `tests/it/` of `render_layout` (step 1 of RFD 26). The records `AnimationFrame`,
  `Reconstruction` and `TextFrame` become public, because `render_sprites`, `render_deferred`
  and `render` read them.
- The generator writes the path of `RenderPath` in `render_frame`, and the layout of the depth
  pyramid from `depth_pyramid::ENTRY` of `render_format`. One test compares that entry with the
  row of the layout table that makes the WGSL text.
- The 8 files of bindings stay in the crate of their pass. The table of binding owners in the
  generator gives the path of each file. In step 10 each path is in `render`. Steps 11 and 15
  change the paths of the files that move. The generator reads only the records of
  `render_layout`, so it needs no dependency on a crate above it.
- A binding file names `Words` of `render_sprites` and the size constants of `render_layout`. Thus
  `render_layout` holds no function of a bind group and no word array.
- After step 11, five layouts of `render_deferred` have a user in another crate. `pipeline.rs`
  of `render` reads `gbuffer`, `present`, `transparency` and `transparent_gbuffer`. `cull.rs` and
  `show.rs` read `depth_pyramid`.
- The users read these layouts in `RenderStartup` and in `RenderSystems::Prepare`. At that time
  no `DeferredFrame` exists, and `Hiz` exists only on the full path. Thus a method that takes
  `self` cannot give a layout.
- Each layout is an associated function of the type that owns its bind group:
  `DeferredFrame::gbuffer_layout` and `DeferredFrame::present_layout`, `TransparencyTargets::layout`
  and `TransparencyTargets::gbuffer_layout`, and `Hiz::pyramid_layout`. A layout needs no device,
  so each function takes no argument. Each binding module of `render_deferred` stays `pub(crate)`.
- Two tests name a binding module of `render_deferred` today. The present test of `gpu.rs` stays
  in `render`; it reads the binding index from `DeferredFrame::present_layout()`. The `hiz` row of
  `world_shaders.rs` becomes a unit test in `hiz.rs`, inside the crate.
- `shallow-module` counts a function that only calls another function as that other function.
  Thus the 5 `layout` functions count as shown, and each one is a thing of its own.
- The lint reports a crate when three conditions are true: it shows more than 7 functions, one
  list is longer than 7, and it hides no more functions than it shows.
- A crate that shows the 16 bind groups shows 32 functions, one pair for each group, and each
  group has one user crate. Section "Status" gives the measurement of step 10.
- A shader file changes its import path when it changes its crate. The paths of the form
  `mcrs_minecraft_render::shaders::include::` are in 92 lines of `render`, 2 lines of
  `gui_render` and 2 lines of `light_render`. The two resolvers of the tests get each package.

**The tests.** Each test goes to the crate of the items that it reads. No test of a lower crate
compiles an entry shader of an upper crate.

| Test of today | Goes to |
|---|---|
| `gpu.rs`: the fog value, the improved transparency, the cloud image | `render_layout`; the three kernels take only the text of `include/fog.wesl` |
| `gpu.rs`: the section cull | `render_terrain` |
| `gpu.rs`: the blended draw and the present pass | `render` |
| `gpu.rs`: the panorama | `render_panorama` |
| `terrain_pipeline.rs`, `terrain_seams.rs` | `render` |
| `world_shaders.rs`, by row of each table | the panorama rows to `render_panorama`, the cull rows to `render_terrain`, the pyramid rows to `render_deferred`, each other row stays in `render` |
| the unit tests of `texture.rs` for the lightmap | `lightmap.rs` of `render_deferred` |
| the unit tests of `frame.rs` | `camera_origin.rs` of `render_frame` |
| the layout tests of `shader_layout.rs` and the bless test | `tests/it/` of `render_layout` |

Five crates then need the WESL resolver and the test device of `world_shaders.rs` and `gpu.rs`.
Step 9 moves the two to the new crate `mcrs_minecraft_render_fixtures` in `tools/fixtures/`
(determination 19 of RFD 14). The crate depends on no render crate: a test gives it the name
and the directory of each shader package. Thus no dev-dependency makes a cycle.

**The witnesses.** The author made the 8 crates as scratch crates with these dependency lists
and gave each user its new list. `cargo tree` then gave the stand-alone tree of each crate. The
trees prove the paths for the declared edges; the script and a reading of the split files gave
the edges.

| Witness | Its tree holds | Its tree does not hold |
|---|---|---|
| the layer rule; `entity_gpu` after step 14 | `render_format` (48 crates, `wgpu`, no crate of Bevy) | each other part (7 pairs) |
| `light_render` | `render_format`, `render_frame`, `render_layout` | `render_deferred`, `render_sprites`, `render_panorama`, `render_terrain`, `render` (10 pairs: 5 for `render_frame`, 5 for `render_layout`) |
| `entity_render` | the three above, `render_deferred` | `render_sprites`, `render_panorama`, `render_terrain`, `render` (4 pairs of `render_deferred`) |
| `render_probe` | the four above, `render_sprites`, `render_terrain` | `render_panorama`, `render` (4 pairs) |
| `gui_render` | the crates of `entity_render`, `render_sprites`, `render_panorama` | `render_terrain`, `render` (2 pairs that no row above has: `render_sprites` and `render_terrain`, `render_panorama` and `render`) |
| `render_panorama` | `render_format`, `render_frame` | `render_layout` (1 pair) |

`light_render` holds `render_layout`, because `volume.wesl` imports two files of the shader
library, and the library is embedded by the plugin of `render_layout`.

The table covers the 28 pairs: 7, 10, 4, 4, 2 and 1. 27 pairs have a witness outside the cut.
The pair `render_frame` and `render_layout` has only `render_panorama`, a part of this cut.
`panorama.rs` names `WorldPass`, `descriptor` and `uniform_buffer` of `render_frame`, and no
record, no binding and no word of `render_layout`. Its shader imports only `finish.wesl`. Open
question 6 asks for the ruling.

**The differences from RFD 26.** The row of `render` in RFD 26 is a plan without a measurement.
This cut differs in four points.

- No sky part and no world text part. Only `client` names them, so neither has a witness.
- The shader layout is not a part of step 3. Its two files are test modules, and the files that
  they write name Bevy types. They are the tests of `render_layout`.
- The panorama is a crate, not a file of `gui_render`. `gui_render` has 16 entries.
- The terrain store leaves `render`. `render_probe` and `gui_render` are the witnesses.

**The parts that have no cut.** `sky.rs`, `world_text.rs` and `name_tag.rs` stay in `render`.
Only `client` names them, and `pass.rs` draws the sky inside the G-buffer system. No production
crate takes one of them without the passes. A cut waits for a crate of the client that takes
the sky or the world text alone; the count does not need it.

### The profile rows

Each row goes to `crates/profiles.json` in the pull request that makes its root crate.

| Profile | Root crate | Refuses | Purpose |
|---|---|---|---|
| Kernel caller | `entity_library` | `bevy*`, `wgpu`, `tokio` | the witness of step 3 |
| Bot | `entity_view` | `wgpu`, `bevy_render`, `bevy_window`, `winit` | keeps the witness `gui_figure` true |
| Kernel caller | `render_format` | `bevy*`, `tokio` | the witness of step 3 for step 9 |
| Kernel caller | `entity_gpu` | `bevy*`, `tokio` | the witness of step 3 for step 14 |
| Kernel caller | `mesh` | `bevy*`, `wgpu`, `tokio` | keeps the fact of today true |
| Model and structure viewer | `block_model` | `mcrs_minecraft_network`, `tokio`, `wgpu` | keeps the fact of today true; `wgpu` needs open question 1 |

No cut of this RFD passes only by a profile, except `entity_library`, `render_format` and
`entity_gpu`. The rows of `mesh` and `block_model` are guards.

### The texts that change

- The root `Cargo.toml`: the workspace dependencies. Each step changes it.
- `.deslop-please.allow`: one line ends in each step that closes a crate.
- `docs/crates.md`: the new crates replace the six lines.
- `.agents/rules/rendering.md`: the `paths` header. `AGENTS.md`: the table of rules.
- `docs/player-render.md`, `docs/entity-render.md` and `docs/entity-render-budget.md`: the crate
  map of the entity renderer.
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
| 8 | `render`; `use` lines of `entity_render`, `gui_render`, `light_render`, `client` | stage A: the 9 changes of section "`render`" | `render` 53, 55 | none; the tests of the five crates; `Terrain` has no field `sprites` and no method that names the pyramid | 9, 10, 11, 14, 15 |
| 9 | `render`, new `render_format`, `render_frame`, `render_fixtures` in `tools/fixtures`; `use` lines of the 6 users | the resolver and the test device of `tests/it/` go to `render_fixtures`; 7 files leave, and `frame.rs` and `frame_view.rs` split; 3 items of `lib.rs`; 4 constants to `world_targets.rs`; `finish.wesl` and the 2 texts change their import path; the generator writes the two new paths; the profile row of `render_format` | `render` 55, 48; `render_format` 6; `render_frame` 14 | the tree of `render_format` holds no crate of Bevy; the pair `render_frame` and `render` gets its witness, `light_render`, in step 10 | 8, 10, 11, 14, 15 |
| 10 | `render`, new `render_layout`; the shader imports of `gui_render` and `light_render` | `shared_types.rs` and `shaders/include/`; the 2 generator files go to `tests/it/`; the 8 binding files and `words.rs` stay in `render`; the import paths of 96 shader lines | `render` 48, 45; `render_layout` 4 | `light_render` holds `render_layout` and not `render`; the pair with `render_frame` gets its witness, `render_panorama`, in step 11 | 8, 9, 11, 15 |
| 11 | `render`, `render_frame`, new `render_deferred`, `render_sprites`, `render_panorama`; `use` lines of `entity_render`, `gui_render`, `client`, `client_gui`; `Budget` in `client` and `client_terrain` | 11, 5 and 1 files: `gbuffer_bindings.rs`, `transparency_bindings.rs` and `hiz_bindings.rs` go to `render_deferred`; `words.rs` and `staging.rs` go to `render_sprites`; `improved_transparency.rs` goes to `render_frame`; `show.rs` and `fit_deferred_frame.rs` stay in `render`; `world_image.rs` ends; `init_terrain` gives `init_sprites`, `init_staging` and `init_lightmap` to their files; `write_animation_frames` goes to `sprites.rs`; the 5 layout functions; the sets `DeferredFrameSystems`, `SpritesSystems` and `LightmapSystems`; 4 items of `lib.rs` go to `sprite_upload.rs`, `PinnedTick` to `sprite_animations.rs`; the generator writes the new paths | `render` 45, 26; `render_frame` 14, 15; `render_deferred` 14; `render_sprites` 8; `render_panorama` 3 | `entity_render` holds `render_deferred` and not `render`, `render_sprites`, `render_panorama`; `gui_render` holds `render_sprites`, `render_panorama` and not `render`; `render_sprites` does not hold `render_deferred` | 8, 9, 10, 14, 15 |
| 12 | `entity_render`, new `entity_library` | 12 files and `build.rs`; the profile row | `entity_render` 39, 27; `entity_library` 13 | the profile check | 3, 4, 13 |
| 13 | `entity_render`, new `entity_view` | 9 files and `EntitySlotSystems`; the new plugin in `entity_view_plugin.rs`; `EntityPasses` and `entity_passes` to that file; `use` lines of `gui_figure`, `client`; the profile row | `entity_render` 27, 18; `entity_view` 11 | `gui_figure` holds `entity_view` and not `entity_render`, `render` or `wgpu` | 4, 12, 14 |
| 14 | `entity_render`, new `entity_gpu`; `entity_library`, `entity_view`, `gui_render` | 13 files, `shaders/`, `tests/`, `benches/`, `examples/`; the inputs of section "The GPU part"; `SlotRecords`, `RecordRange` and 2 view constants to `entity_library`; `FigureSurface`; the profile row | `entity_render` 18, 4; `entity_gpu` 15 | the tree of `entity_gpu` holds no crate of Bevy; the profile rows of `entity_gpu` and `entity_view` | 8, 9, 11, 13 |
| 15 | `render`, new `render_terrain`; `use` lines of `render_probe`, `client` | 12 files: the 10 files of the terrain store without `staging.rs`, and `terrain_bindings.rs`, `cull_bindings.rs`; `model_depth_bias.rs` and `world_fog.rs` end; 3 systems and `draw_layer_group` of `pass.rs`; 12 items of `lib.rs`; `TerrainPlugin` to `terrain_plugin.rs`; the generator writes the new paths; the line of the baseline ends | `render` 26, 15; `render_terrain` 15 | `render_probe` holds `render_terrain` and not `render`; `gui_render` holds neither | 8, 9, 10, 11 |

Steps 3 and 4 touch no file of steps 1 and 2 except the three shared texts. Steps 12 and 13 can
run before step 8. A pull request that changes `render`, `mesh`, `block_model` or a crate
`*client*` needs a run of the skill `run-client` before it merges.

The order of the last steps is 8, 9, 10, 11, 14, 15. Each lower part is a hub of the parts
above it, so each step runs alone.

- Step 9 has no witness of its own for the pair `render_frame` and `render`. `volume.wesl` of
  `light_render` imports the shader library, and the library is in `render` until step 10. Thus
  steps 9, 10 and 11 merge one after the other.

- Step 14 waits for steps 8 and 9. It needs `render_format`, and it needs the resources `Hiz`,
  `PyramidLevels` and `Lightmap` in place of `Terrain`. It does not wait for step 10. It can
  merge after step 9 when the kernel is urgent; the pair of step 9 then waits one step more.
- Step 10 has no witness of its own for the pair `render_frame` and `render_layout`. Each user
  of `render_frame` holds `render_layout` before step 11 makes `render_panorama`. Thus steps 10
  and 11 merge one after the other.
- Step 11 checks `shallow-module` on `render_sprites` and `render_deferred`. `Words` shows more
  than 7 functions, so `render_sprites` must hide more functions than it shows. `render_deferred`
  shows about 10 things and about 14 of about 47 working functions. A finding sends step 11 back
  to this RFD.
- `render` keeps its line of the baseline until step 15. `entity_render` loses its line in
  step 14.
- Each step that makes a crate adds the path of the crate to the header of
  `.agents/rules/rendering.md` and one line to `docs/crates.md`.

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
- **The crates `render_sky` and `render_world_text`.** Only `client` names the sky and the world
  text, so neither crate has a witness. They stay in `render`, which has 15 entries.
- **`fit_deferred_frame.rs` in `render_deferred` with a new resource of the transparency
  support.** One system of `render` writes the resource from `DeferredPipelines`. The resource is
  a copy of `tinted` for one reader. The chosen design costs one set and one entry of `render`.
- **The five layouts in a resource of `render_deferred`.** The resource holds descriptors that
  need no device, and it adds one more order edge in `RenderStartup` for each reader.
- **`SpriteBudget` as a copy of two fields of `Budget`.** Then the tint size and the upload
  size are two copies of one setting. `Budget` holds the one `SpriteBudget` instead.
- **The lighting pass in `render_deferred`.** The lighting pass binds the view group and the
  draw group of the terrain. It stays with the passes that draw the terrain.
- **The records in `render_format`.** `shared_types.rs` is a file of the generator, and the
  kernel of the entity renderer reads no record of it.
- **A generator crate in `tools/` and one layout table in each pass crate.** Then each file of
  bindings goes to its pass. No production crate takes one file of bindings without the other
  files, so the move has no witness, and it adds a crate.
- **Bindings in plain `wgpu` types in a crate without Bevy.** The bindings name `Words` and
  `RenderPath`, and `Words` holds types of `bevy::render`.
- **`bevy_shape` in `render_format` for the frustum planes.** Its tree holds no `bevy_ecs`, but
  the profile row then cannot refuse `bevy*`.
- **`SlotUpload` as a plain struct in `entity_library` with a resource around it in
  `entity_view`.** The borrowed `SlotRecords` gives the same boundary and no second type.
- **The lightmap in `render_sprites`.** Then `entity_render` holds `render_sprites`, and no crate
  separates `render_sprites` from `render_deferred`.
- **The first plan of step 14 with 9 files.** `entity_gpu.rs` names three more files, and two of
  the crates that the 9 files name hold `bevy_ecs`.
- **A feature in place of a crate, a module directory, a merge of two files, `shaders/` moved
  out of `src/` to lower a count.** RFD 26 refuses each of them.

## Open questions

1. **The profile "Online world map".** Its row refuses each crate of layer 5 and higher, and
   `mesh` is in layer 7. Two fixes exist: change the row to "layers 5, 6 and 8, `wgpu`,
   `bevy_render`", or move the three mesh crates to `crates/rules`. Which one? RFD 2 also names
   a skin viewer, and the table of RFD 26 has no row for it. Does it get a row that refuses
   `network` and `tokio`?
2. **The GPU kernel of the entity renderer without Bevy.** The proposal answers yes: step 3 of
   RFD 26 is the criterion of step 14. The tests, the bench and the example are hosts without
   Bevy today, and the scratch tree of the kernel holds no crate of Bevy. Does the maintainer
   accept the inputs of section "The GPU part", and the direct dependency of `gui_render` on
   `entity_gpu`? `render_format` is 4 files of values and 2 shader texts. Condition 5 of step 3
   asks for one model or one kernel. Does the frame format of the world pass count as one
   model? If not, the kernel has no place for these items below Bevy.
3. **The panorama.** The proposal makes the crate `render_panorama` in `crates/render/gui`, with
   3 entries. `gui_render` has 16 entries and cannot take the file. `gui_render` is the witness:
   it holds the panorama and not the terrain. Does the maintainer accept a crate of one pass?
4. **The names.** `mesh_block`, `resource_set`, `block_model`, `entity_geometry`,
   `entity_visual_frame`, `entity_view`, `entity_gpu`, the seven `render_*` names and the
   resources `WorldLight`, `WorldFrameView`, `PyramidLevels` and `FigureSurface` are proposed.
   A crate `resource_pack` exists in layer 4, and `resource_set` is near to it.
5. **The feature `test-support` of `model`.** It gates four functions that only tests call. Does
   it move to `resource_set` without a change, or do the functions go to a fixtures crate in
   `tools/`, as determination 19 of RFD 14 says for a fixture?
6. **A part of the cut as a witness.** The pair `render_frame` and `render_layout` has one
   witness, `render_panorama`. Its user `gui_render` holds both crates. Determination 14 of
   RFD 14 asks for a production crate, and `render_panorama` is one. Is it a valid witness? If
   not, the pair is one crate: the two `lib.rs`, the two `shaders/` and the two plugin files
   merge. It has 15 entries after step 10 and 16 after step 11, because step 11 moves
   `improved_transparency.rs` to `render_frame`. Then step 11 needs another file list.
7. **The entries of the binding files. Decided on 2026-12-10.** The 8 binding files stay with
   their passes. The first file lists gave `render_deferred` and `render_terrain` 16 entries
   each. The lead accepted these moves: `show.rs` with its bindings stays in `render`,
   `improved_transparency.rs` goes to `render_frame`, and `words.rs` and `staging.rs` go to
   `render_sprites`. The implementer of step 11 found that the move of `fit_deferred_frame.rs`
   fails. The file reads `DeferredPipelines`, which stays in `render`. Thus the file stays in
   `render`, and the set `DeferredFrameSystems` of `render_deferred` orders its edge.
   `render_deferred` has 14 entries, and `render` has 15 after step 15. Each crate makes its own
   resources in `RenderStartup`. The types that own the bind groups give the 5 shared layouts.
   The merge of the binding files of one crate stays refused, because it merges files only to
   lower a count.

## What is not measured

- The lints `shallow-module` and `module-cycle` did not run on a scratch tree of the new crates.
  Step 10 is measured; section "Status" gives the result.
  `mesh_format`, `render_format` and `render_frame` are vocabularies, so `shallow-module` can
  report them. Each step runs the lint; a finding sends the part back to this RFD.
- The moves of steps 11 and 15 that the binding files cause. The author read the `use` lines and
  the registrations of the systems only. `render_frame`, `render_terrain` and `render` get
  exactly 15 entries, so they have no margin.
- The 5 layout functions, the three new sets and `SpriteBudget` are not built. The sync points
  of `RenderStartup` come from the source of `bevy_ecs` 0.20.1; no build ran them.
- The counts of `shallow-module` for `render_deferred` are estimates from a reading of the files.
  The lint did not run on the crate.
- Step 4 is measured. `deslop-please` reports no finding for `entity_visual`,
  `entity_visual_frame` and `trig`. The lint baseline loses one line and gets none.
- The stand-alone tree of a new crate does not exist before the cut. The costs that a witness
  stops paying come from the `use` lines of the files.
- `variant_source.rs` of `entity_library` names `registries` and `game_registries`. The author
  did not read the tree of `game_registries` for Bevy.
- The counts of `render` after stage A are a plan, not a build. The witness table is measured
  on scratch crates that hold only the dependency lists.
- The edges of `pass.rs`, `pipeline.rs` and `terrain.rs` by item. The script reads a file as one
  part; the author read the three files for the items that go to `render_terrain`.
- The registration of the two texts of `render_format` with `Shader::from_wesl`. The path rule
  is read from the source of `bevy_shader` 0.20.1; no build ran it. If an import does not
  resolve, step 9 stops and the part goes back to this RFD.
- The five side planes with `glam` against the planes of `bevy::shape`. Step 8 compares both
  results before it removes the old code.
- `PyramidLevels` against `depth_pyramid_levels`. The order of its writer makes the two values
  equal in each frame; no frame ran to compare them. Step 8 compares them in a client run.
- The order sets of section "`render`" come from a reading of the systems. No ambiguity check
  ran on a schedule of the new crates.
- `render_terrain` has 14 entries only with the placements of section "`render`".
- The tests, the benches and the examples of each crate except `render` and `entity_render`:
  which module moves to which crate.
- The split of `world_shaders.rs` by row. The author read the test names and the imports, not
  each row of each table.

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
- A new edge from `light_render` to a crate above `render_layout`, from `render_panorama` to
  `render_layout`, from `entity_render` to `render_sprites` or `render_terrain`, or from
  `render_probe` to `render`.
- A crate of the client that takes the sky or the world text without the terrain passes. It is
  the witness that `render_sky` and `render_world_text` do not have today.
- A file of bindings that names a type of a crate above the crate of its pass.
- A binding module that is public outside the crate of its pass. Step 10 keeps the `pub`
  modules of today for the tests of `render`; the cut steps make them `pub(crate)`.
- A function of `render_layout` that a crate above calls, other than the methods of `DrawArgRow`.
- A new file in `entity_gpu`. The crate has 15 entries.
- A new file in `render` after step 15. The crate has 15 entries.
- A new reader of `DeferredPipelines` in a crate below `render`.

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

- `dimensions`, `eye_height` and `box_height` are methods of `ClientEntity`. **Superseded** on
  2026-12-30: the functions `entity_size` and `entity_box` of `mcrs_minecraft_entity_visual` give
  the size, the eye height and the box of each entity type.
- `alerp` is a function of `mcrs_minecraft_trig`.

2026-12-09: the cut of `render` and the GPU part of `entity_render` have a measured design. The
author read the files at commit `8b37db707` and made the 8 crates of `render` and `entity_gpu`
as scratch crates for the trees at commit `3c895b1f8`. The first plan of step 14 failed with 9
files; the kernel is now 13 files, and it names no crate with Bevy. `render` gets 7 new crates
in place of 6: `render_sky` and `render_world_text` have no witness and stay in `render`, and
the terrain store leaves as `render_terrain`. Step 15 is new. Open questions 2 and 3 have a proposed
answer, and question 6 is new. One pair of the 28 has only a part of the cut as the witness.

2026-12-10: the lead accepts open question 2: the kernel inputs of section "The GPU part" and the
direct dependency of `gui_render` on `entity_gpu`. `Hiz::pyramid` is a new accessor of `render`
for the kernel. `FULL_RIG_CAP` moved to `entity_gpu`, because its example reads it.

`entity_gpu` is not `#![no_std]`. Its dependency `mcrs_minecraft_core` pulls `serde` and `flate2`
with `std`, and `entity_library`, `entity_model`, `mesh_format` and `render_format` depend on it.
The crate builds for `wasm32v1-none` only when `mcrs_minecraft_core` does. This is an open point.

2026-12-10: step 10 has a new design. The first build of step 10 moved the 8 binding files and
`words.rs` to `render_layout`. The lint refused it: "`mcrs_minecraft_render_layout` is
shallow: it shows 46 of its 61 functions". The crate showed 34 things, and `Words` showed 14
functions. 32 of the 46 functions are the `layout` and `entries` pairs of the 16 bind groups.
Each group has one user crate. Thus `render_layout` now holds only what a second crate reads: the
records, `DrawArgRow`, the shader library, its plugin and the generator. The binding files and
`words.rs` stay in `render`, and the generator writes them there. The author built this design
on commit `b9becda34`. `deslop-please` reports no finding for `render_layout`, and
`cargo run -p xtask -- lint-baseline` keeps 20 lines. `render_layout` has 6 working functions,
the methods of `DrawArgRow`. The new design moves 5 more files in steps 11 and 15; open
question 7 asks for the ruling.

2026-12-10: the lead decided open question 7. The implementer of step 11 found three gaps in
the rule "each file goes to the crate of its readers". `fit_deferred_frame.rs` stays in
`render`. Each crate makes its own resources in `RenderStartup`. The types that own the bind
groups give the 5 shared layouts.

2026-12-10: the lead ruled on the four questions of the amendment of step 11.

- The attribution of open question 7 and the choice of `fit_deferred_frame.rs` in `render` are
  the lead's ruling.
- `SpriteBudget` is a type of `render_sprites`, and `Budget` holds it as one field. `Budget` is
  the one source of the two values.
- The two test changes of section "The generator" are in the scope of step 11.
- `attachment`, `depth_view` and `Sprites::new` are not public.

2026-12-10: the lead ruled on three facts that the implementer of step 11 found.

- `upload.rs` stays in `render` and replaces the animations of `Sprites` after each sprite
  upload. The replacement moves into `Sprites::update`, which reads the same upload. The field
  `animations` stays private, and the behaviour does not change.
- `Hiz::build` is public. `cull.rs` and `pass.rs` of `render` call it.
- The panorama tests and the unit test of `hiz.rs` compile their WESL text with `wesl::compile`
  and `ShaderSources` in each test, without shader definitions. No test helper is shared, and
  no item becomes public for a test.

2026-12-10: the lead accepted two facts of step 11.

- `write_animation_frames` is in `sprites.rs`, not in `sprite_animations.rs`. In
  `sprite_animations.rs` it reads `Sprites`, and `sprites.rs` reads `SpriteAnimations`: the two
  files make a module cycle. `advance` and `TICKS_PER_SECOND` are `pub(crate)`.
- The binding files of `render` name `Words` of `render_sprites`, not a `Words` of their own
  crate. `SpriteBudget` is in `sprites.rs`, and `Budget` holds it in the field `sprites`.

2026-12-10: the lead ruled on four gaps of step 15.

- `cull_frame` and `build_occlusion` are gated by `frame_ready`, which reads `DeferredPipelines`
  of `render`. A public set `TerrainCullSystems` in `cull.rs` of `render_terrain` holds the two
  systems, and the plugin of `render_terrain` registers them. `TerrainPlugin` of `render`
  configures the set with `run_if(frame_ready)`. `DeferredPipelines` changes in the prepare
  phase of `Render`, not in `Core3d`, so the condition of the set gives the same result.
- `full_path` is one public run condition of `render_frame`, in `render_path.rs` beside
  `RenderPath`. `render` and `render_terrain` use it, and the private copy of `render` ends.
- `WorldView` is public in `render_terrain`, and `render` imports it.
- `terrain_bindings` is `pub(crate)`, as the binding modules of `render_deferred` are. The test
  `terrain_pipeline.rs` goes to `render_terrain` with the items that it reads.

2026-12-10: the lead revised the ruling on the terrain bindings.

- The test `terrain_pipeline.rs` compiles `greedy.wesl` and `model.wesl` of `render`. Thus it stays
  in `render`, the crate that sees both crates.
- The test reads the binding indices from the public layout functions of `Terrain`, as the test of
  step 11 reads `DeferredFrame::present_layout()`. `terrain_bindings` stays `pub(crate)`.
- `Terrain::view_layout()` and `Terrain::draw_layout(path)` are associated functions that return
  the descriptor through `terrain_view::layout()` and `terrain_draw::layout(path)`. `Bindings`
  builds the two descriptors once through these two builders and stores them. The
  pipelines of `render` borrow them through `Terrain::view_bind_group_layout()` and
  `Terrain::draw_bind_group_layout()`. Superseded on 2027-01-02: the pipelines of `render` call
  `Terrain::view_layout()` and `Terrain::draw_layout(path)`. Each layout depends only on the render
  path, thus `Bindings` stores the path and not a copy of the two descriptors.
- The test reads the draw group of the full path in the order of its entries. A change of that
  order breaks the test.
- `cull_frame` and `build_occlusion` are in `terrain.rs`, beside the other systems of the store.
  `cull.rs` keeps `Cull` and `TerrainCullSystems`. Thus `cull.rs` does not import `terrain.rs`,
  and the two modules make no cycle.
