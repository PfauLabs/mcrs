# RFD 66: Custom entity packs, resource-pack loading and `data`/`rules` CPU pose

- Authors: HRM6996
- State: discussion
- Labels: crate, render, client

This RFD proposes how `mcrs` opens its Bedrock entity and Molang pipeline to external clients and
servers without adding a second loader, a second host-input model or a parallel renderer. It
addresses the requirements listed on issue #1403 and the review comments on this pull request.

Layer names in this RFD follow the directories under `crates/` and the ranks of
`xtask/src/layer_dependencies.rs` (`base` = 0, `wire` = 1, `network` = 2, `data` = 3, `rules` = 4,
`engine` and `render` = 5, `vanilla` = 6, `app` = 7). In #1403, "layer 4" refers to the
`data`/`rules` layer below `engine` and `render`.

Where a sentence records a requirement from the maintainer's comment on #1403, the text marks it
**Required in #1403**. Every other design choice is **Proposed** for determination in the review of
this pull request before the RFD moves to `published`.

Related work: #1403 (this RFD), #1109 (render boundary and WGSL-derived layout refactor), #1234
(llvmpipe 128 MiB storage-buffer limit), #1296 (per-entity hide and player skin pixels), #1300
(prerequisite: overlay resource packs with directory merging), `docs/molang.md`,
`docs/entity-render.md`, `docs/entity-render-budget.md`, RFD 2
(`docs/rfd/0002-mission-principles-values.md`), and RFD 51 (`docs/rfd/0051-crate-boundaries.md`).

## Problem

`mcrs` already compiles Bedrock `.geo.json`, `.animation.json`, `.entity.json` and
`render_controllers` into a GPU compute pose, cull, expand and draw pipeline. Today, four walls
prevent external clients and servers from using it:

1. **Closed pack loading.** `EntityAssets::build` hardcodes `EntityPack::repository()`, which embeds
   `assets/mcrs/entity/` via `build.rs` and `include_str!`. External hosts must either bypass the
   entity pipeline or maintain their own `std::fs` loader and renderer.
2. **Vanilla-only definition key.** `EntityAssets.kinds` maps only `EntityType -> usize`, so custom
   entity models with non-vanilla identifiers have no key in the renderer.
3. **Render-only CPU geometry, animation and locators.** `mcrs_minecraft_entity_model`,
   `mcrs_minecraft_entity_geometry` and `mcrs_minecraft_entity_animation` sit under
   `crates/render/entity/`, even though they depend on neither Bevy nor `wgpu`. Servers cannot link
   them to compute posed attachment points (Bedrock `locators`) or posed cube geometry for
   ballistics, seats or hit detection.
4. **GPU table, cap and boundary walls.** Static `models`, `bones` and `variants` tables sit in
   64 KiB `var<uniform>` bindings; `cutout` allocates dense
   `textures * (cuboids + 2 * explicit_faces)` bytes; `fitting_capacities` scales `bone_matrices`
   and `faces` by global maxima across all definitions; and `EntityRenderState` / raw `EntityGpu`
   buffers are `pub(crate)`, leaving external passes with no way to draw posed entities.

Separately, `pose_program.rs` still rejects `PureInput::Variable`, aborts the whole definition on
any `ChannelClass::State` channel, and rejects non-zero `start_delay` / `loop_delay`. That defect
is already covered by the published design of `docs/molang.md` (§5.1, §10.1) and
`docs/entity-render.md` (§4.5); per #1403 it needs no new determination and moves in parallel as a
separate pull request (Track A.1).

## What is known

All `mcrs` source facts and `cargo tree` results were checked at commit `7d28aa00ce` (`origin/main`).
Each group states whether it is **read from source**, **measured from an external corpus**, or
**calculated (not yet measured on GPU)**.

### Current `mcrs` crates and loading paths (read from source)

| Fact | Source |
|---|---|
| `EntityPack::repository()` embeds 12 JSON files (3 each in `entity/`, `animations/`, `geometry/`, `render_controllers/`); `build.rs` uses non-recursive `read_dir` and skips `geometry/block/` (20 files), matching `entity_pack.rs` | `crates/render/entity/mcrs_minecraft_entity_library/build.rs`, `src/entity_pack.rs` |
| `assets/mcrs/entity` is already bundled into `web_assets.bin` for `wasm32` builds, and `ResourceSet::load` already reads `mcrs/entity/geometry` from `AssetSourceId::Default` for `BlockEntityModels` | `crates/app/mcrs_minecraft_client/build.rs`, `crates/render/model/mcrs_minecraft_resource_set/src/block_entity_model.rs` |
| `ResourceSet::load` reads `"vanilla"` (`AssetSourceId::from("vanilla")`) through `mcrs_minecraft_client_jar::is_resource` (8 folders: `equipment`, `blockstates`, `models`, `textures`, `items`, `atlases`, `font`, `lang`), and separately reads only the 3-entry `BLOCK_ENTITY_DIRECTORIES` list from `AssetSourceId::Default` | `crates/render/model/mcrs_minecraft_resource_set/src/resource_set.rs`, `crates/data/registry/mcrs_minecraft_client_jar/src/resource.rs` |
| `PackLayers` lives in `crates/engine/core/mcrs_minecraft_assets/` (`Layer::Engine`) and passes `read_directory` and `is_directory` straight through to `self.inner` without merging overlay directories | `crates/engine/core/mcrs_minecraft_assets/src/packs.rs` |
| `PackFiles::add_file` rejects duplicate paths with `Err(PackError::Duplicate)` | `crates/data/registry/mcrs_minecraft_resource_pack/src/pack_files.rs` |
| `EntityAssets.kinds` is `HashMap<EntityType, usize>`, `EntityPack::repository()` is called inside `EntityAssets::build`, and `add_pack` is `pub(crate)`; `EntityAssets.variants` and `box_size` also still consult `EntityType` | `crates/render/entity/mcrs_minecraft_entity_view/src/entity_assets.rs`, `crates/render/entity/mcrs_minecraft_entity_library/src/entity_library.rs` |
| `SKIN_SLOTS = 256` 64×64 skin slots are appended after pack textures; `texture_identifier` maps bare paths to `minecraft:`; `EntityLibrary::build` drops definitions past `MAX_DEFINITIONS = 16` and textures past `MAX_ARRAYS = 8` with only a diagnostic warning | `entity_assets.rs`, `entity_library.rs` |
| `VariableLayout` and `Variables` implement the dense `f32`/`bits` column with an `is_set` flag per slot and no dirty tracking; `lowering.rs` auto-declares read-only `variable.*` references seen during `Rig::compile` (not variables used only in render controllers); `EntityAnimation::variables()` returns `&Variables` only | `crates/base/math/mcrs_molang/src/layout.rs`, `src/lowering.rs`, `crates/base/math/mcrs_molang_vm/src/subject.rs`, `crates/render/entity/mcrs_minecraft_entity_animation/src/entity_animation.rs`, `src/rig.rs` |
| `mcrs_molang` supports a custom `QueryHost` with per-property return types and comparison checks (used by `query.block_state` in `BlockQueries`), `Arguments::Literals(1)` with numeric `LiteralKey::Number` (used by `head_x_rotation` / `head_y_rotation` in `EntityQuery`), and `Arguments::Literals(2)` with `LiteralKey::String` (used by `query.equipment_texture`); `docs/spec/molang-queries.md` already lists `query.property` returning `number or string` | `crates/base/math/mcrs_molang/src/query.rs`, `crates/data/block/mcrs_minecraft_block/src/state_condition.rs`, `crates/render/entity/mcrs_minecraft_entity_animation/src/entity_query.rs`, `crates/render/world/mcrs_minecraft_render_controller/src/render_controllers.rs`, `docs/spec/molang-queries.md` |
| `records.rs` defines `INPUT_VALUES = 32` and `InputRecord = 160 B`, whereas `docs/molang.md` and `docs/entity-render.md` still document 16 slots and 96 B | `crates/render/entity/mcrs_minecraft_entity_library/src/records.rs`, `docs/molang.md`, `docs/entity-render.md` |
| `mcrs_minecraft_entity_model` holds 4 pure-geometry files (`lib.rs`, `baked_geometry.rs`, `face.rs`, `space.rs`) and 2 GPU render-format files (`gpu_record.rs`, `cuboid_records.rs`) that depend on `bytemuck` | `crates/render/entity/mcrs_minecraft_entity_model/src/` |
| Bedrock `locators` are already parsed and baked into `BakedLocator { name, bone, position, rotation, ignore_inherited_scale }`; `PoseBinding::model_transforms` computes CPU model-space bone `Affine3A` transforms | `crates/render/entity/mcrs_minecraft_entity_geometry/src/geometry.rs`, `crates/render/entity/mcrs_minecraft_entity_animation/src/pose_binding.rs` |
| `EntityPack::load` compiles `RenderControllers` from `mcrs_minecraft_render_controller` (`crates/render/world/`, `Layer::Render`), which depends on `mcrs_minecraft_entity_animation`, `pack_file`, `molang`, and `molang_vm` (zero GPU or Bevy deps) | `crates/render/entity/mcrs_minecraft_entity_library/src/entity_pack.rs`, `crates/render/world/mcrs_minecraft_render_controller/Cargo.toml` |
| `crates/base/`, `crates/data/`, and `crates/rules/` have zero normal dependencies on `bytemuck` (`mcrs_molang_gpu` uses `bytemuck` only under `[dev-dependencies]`) | `git grep -n bytemuck crates/base crates/data crates/rules` |
| `xtask/src/layer_dependencies.rs` forbids any layer except `Render` and `App` from depending on `Render`, and forbids `Render` from depending on `Network` or `Engine`; `xtask/src/checks.rs` lists `entity_animation`, `entity_geometry`, `entity_gpu`, and `entity_model` in `NO_BEVY_OUTSIDE_LAYERS` | `xtask/src/layer_dependencies.rs`, `xtask/src/checks.rs` |
| `crates/profiles.json` already defines the `kernel-caller` profile (refusing `bevy*`, `wgpu`, `tokio`), which currently covers `mcrs_minecraft_entity_library` | `crates/profiles.json` |

### Crate entry counts and normal dependencies (read from source and `cargo tree`)

Reverse dependencies come from `cargo tree --workspace -i <crate> -e normal --prefix none`. Direct
dependencies come from each crate's `Cargo.toml`. None of these three crates depend on Bevy,
`wgpu`, `tokio`, or any client/server crate.

| Crate | Current path | `src/` entries | Normal dependencies | Direct workspace consumers (normal) |
|---|---|---:|---|---|
| `mcrs_minecraft_entity_model` | `crates/render/entity/` | 6 (4 geometry + 2 GPU records) | `bytemuck` (GPU records only), `glam` | `entity_geometry`, `entity_animation`, `entity_library`, `entity_gpu`, `resource_set` |
| `mcrs_minecraft_entity_geometry` | `crates/render/entity/` | 10 | `glam`, `entity_model`, `mcrs_minecraft_pack_file` (`crates/data/registry/`) | `entity_library`, `resource_set` |
| `mcrs_minecraft_entity_animation` | `crates/render/entity/` | 10 | `glam`, `entity_model`, `mcrs_minecraft_pack_file`, `mcrs_molang`, `mcrs_molang_vm` (`crates/base/math/`) | `entity_library`, `entity_view`, `render_controller` (`entity_gpu` is dev-only) |
| `mcrs_minecraft_entity_library` | `crates/render/entity/` | 13 | adds `half`, `entity`, `entity_geometry`, `entity_visual*`, `render_controller`, `resource_pack`, `molang_gpu`, etc. | `entity_gpu`, `entity_view`, `entity_render`, `client_entity_view`, `client_scene_capture` |

Moving the pure geometry types and `entity_geometry` into `crates/data/entity/` (rank 3) and
`entity_animation` into `crates/rules/entity/` (rank 4) keeps every edge pointing downward in
`xtask/src/layer_dependencies.rs`.

### External client and server workload (measured from an external corpus)

Static inspection (file/JSON/PNG inventory over `assets/` and `crates/`) of one external
tactical-combat client and server built on `mcrs` supplies a concrete non-vanilla Bedrock corpus
and a real server-side pose consumer:

| Metric | Measured value | Current `mcrs` limit |
|---|---:|---:|
| `.geo.json` models | 151 (24.0 MiB raw JSON) | `MAX_DEFINITIONS = 16` |
| `.animation.json` files / clips | 56 files, 991 clips (5.0 MiB raw JSON) | — |
| `.png` textures (all non-UI) | 188 (5.75 MiB), 18 distinct `(w, h)` sizes | `MAX_ARRAYS = 8` |
| Distinct `max(w, h)` array sides | 7 (`16, 32, 64, 128, 256, 512, 1024`) | `MAX_ARRAYS = 8` (combined with vanilla + skins) |
| Total bones across all models | 1,713 (max 53 in one vehicle, max depth 6) | 1,365 in 64 KiB `var<uniform>` |
| Total cubes across all models | 11,148 (max 992 in one vehicle) | — |
| Max hideable parts on one vehicle | 68 (61 destructible deco cubes + 6 ERA plates + rupture tip) | `HIDEABLE_ENTRIES = 16`, `StateRecord.flags: u32`, `LayerChoice::shown_parts: u64` |
| Scalar inputs on one vehicle | 20 floats (turret, RCWS, deploy, steer, 14 wheel offsets) | `INPUT_VALUES = 32` |
| Concurrent clips on one weapon | 1 active clip (max 54 clips defined in one file) | `CLIP_SLOTS = 4` |
| Bedrock `"locators"` entries | 0 / 151 (custom parser omitted `locators`; sockets are named bones like `muzzle_point`, `eject_port`, `slot_optic`, `barrel`, `gun_mantlet`) | already parsed by `mcrs_minecraft_entity_geometry` |
| Molang expressions in `.animation.json` | 0 / 56 (analytic posing runs in ~1,000 lines of custom CPU code instead) | — |

**Server-side consumers of CPU bone poses and sockets (RFD 51 evidence):** pure-CPU server and
shared crates (`glam`, `serde`, no Bevy render, no `wgpu`) evaluate posed bones on vehicles for:
- main cannon, RCWS and MLRS (4×10, 2×3) muzzle origins and firing directions for ballistics;
- barrel-to-world obstacle collision sweeps and RCWS self-obstruction raycasts against own
  `.geo.json` cubes;
- passenger seat and optic anchor world positions;
- multi-part armor-layer raycasts and destructible deco-cube hit detection (including detached
  turret subtree removal).

**Resource-pack workaround today:** the external client wraps
`AssetSourceBuilders::get_mut("vanilla")` with a custom `ErasedAssetReader` to mount its custom
namespace (`items/`, `models/item/`, `textures/item/`, merged `lang/`), while reading Bedrock
`.geo.json`, `.animation.json` and textures directly from disk via `std::fs`.

### GPU table and binding-budget walls (calculated from struct layouts, not measured on GPU)

`gpu_record.rs` asserts `ModelRecord` = 64 B, `BoneRecord` = 48 B, `CuboidRecord` = 32 B and
`ExplicitFaceRecord` = 64 B at compile time. `VariantRecord` (`entity_library.rs`) holds
`u32 + [f32; 2] + u32` = 16 B (no compile-time `assert!`).

| Resource / check | Calculation | Result |
|---|---|---|
| `bones` (`var<uniform>`, 64 KiB WebGPU cap) | `floor(65,536 / 48)` = 1,365 bones max; external corpus = `1,713 × 48` | **82,224 B (80.3 KiB)** — overflows `tables_fit()` by 16,688 B (348 bones) before adding vanilla |
| `models` (`var<uniform>`, 64 KiB cap) | `floor(65,536 / 64)` = 1,024 models max | fits 151 models (9.4 KiB) |
| `variants` (`var<uniform>`, 64 KiB cap) | `floor(65,536 / 16)` = 4,096 variants max | fits 464 variants (`7,424 B = 7.25 KiB`) |
| `cutout` (dense `textures × slots`) | `slots = cuboids.len() / 32 = cuboids + 2 * explicit_faces`. Lower bound (0 explicit faces): `(188 + 256) × 11,148` | **>= 4,949,712 B (4.72 MiB)** before vanilla; rotated / per-face-UV cubes emit up to 13 slots per 6-face cube, leaving unused padding bytes permanently zero |
| `faces` binding 14 in `fitting_capacities` (128 MiB limit, #1234) | `arrays × max_lanes × 3 × 8`; `max_lanes` sums the top `MAX_LAYERS = 4` geometries. Single 992-cube layer × 7 arrays = `166,656 B/rig` (vs frog `2 × 16 × 24 = 768 B/rig`) | `full_rigs` drops from **75,000** to **805** (`93×` loss) for 1 layer (or **704** at `MAX_ARRAYS = 8`); 4 active high-cube layers divide that further |
| `bone_matrices` per rig | `max_bones × 48` (sums top 4 layers). Single layer: pig (6) = 288 B; frog (16) = 768 B; tank (53) = **2,544 B** | `8.8×` vs pig, `3.3×` vs frog for 1 layer |
| Stage storage-buffer slots (`gpu_layouts.rs`) | `POSE`: **8 storage + 3 uniform**; `EXPAND`: **8 storage + 4 uniform**; `DRAW`: **6 storage + 3 uniform** | Merging `models`/`bones`/`variants`/`cuboids`/`cutout` into one storage buffer shrinks `EXPAND` (8→7), keeps `DRAW` at 6 (6→6, 3→1 uniform), and grows `POSE` (8→9, requiring one consolidated binding) |

Gaps against `docs/entity-render-budget.md`: no GPU frame-time or bandwidth numbers exist yet for
large custom rigs or packed storage tables on tiers `M`, `D`, or `W`, and the `Compatibility`
(`rgba32float` bone texture) and `Minimal` (WebGL2 CPU batch VM) paths of `docs/entity-render.md`
§6 are not yet sized for custom rigs.

## Proposal

Keep one pipeline for vanilla and custom entities: vanilla is the default pack, shading stays on the
single deferred path of `docs/entity-render.md` §5.5 (including its reserved emissive channel), and
no mode-toggle flag or parallel entity renderer is added.

### 1. One resource-pack layer for all pack files

**Required in #1403:** no `add_entity_pack` API. Entity packs load through the same resource-pack
layer as vanilla assets, item models, block models and `lang/*.json`.

**Proposed:**
- Wire one ordered resource-pack stack in `crates/app/` (avoiding any `Render -> Engine` edge
  forbidden by `xtask/src/layer_dependencies.rs`): Minecraft vanilla jar → built-in `mcrs` pack
  (`assets/mcrs/...`, native disk or `web_assets.bin`) → host/user overlay packs.
- Resolve file overrides inside the `ErasedAssetReader` layer **before** populating `PackFiles`,
  because `PackFiles::add_file` rejects duplicate paths.
- Rely on **#1300** (directory-merging overlay resource packs, open PR #1380) as a **prerequisite**
  to Step 2 so `ResourceSet::load`'s `read_tree` discovers new custom `.geo.json`,
  `.animation.json`, `.entity.json`, and texture files added only in overlays.
- Extend `ResourceSet::load` to collect entity pack directories from `AssetSourceId::Default` (and
  overlays) into `ResourceSet::files()`. Keep `mcrs_minecraft_client_jar::is_resource` narrow for
  vanilla jar resolution so `web_rule()` / `is_web_resource()` do not unexpectedly change which jar
  folders ship in web builds, and preserve the `!path.starts_with("geometry/block/")` filter so the
  20 block-entity geometries do not enter entity packs.
- Remove `EntityPack::repository()` and `mcrs_minecraft_entity_library/build.rs`'s `include_str!`
  embed from production loading (which also removes an out-of-folder `include_str!` blocker to
  publishing crates). Vanilla mobs (`pig`, `frog`, `player`) load through the exact same loader as
  any custom pack, and future `animation_controllers/` reuse the same folder scan.
- On a headless server (no Bevy, no `ResourceSet`), the same pure loader reads from any
  `(&str, &[u8])` / `PackFiles` source.
- Custom pack texture references must carry an explicit namespace (`yourmod:...`), because
  `texture_identifier` defaults bare paths to `minecraft:`.

### 2. Client entity identifier as the definition key

**Required in #1403:** replace `HashMap<EntityType, usize>` with lookup by client entity identifier
(`minecraft:pig`, `yourmod:turret`). Vanilla maps `EntityType` to its canonical identifier. The
protocol does not change.

**Proposed:**
- Key `EntityAssets` and `assign_slots` by client entity identifier through one uniform lookup
  path (no `if vanilla else custom` branch).
- Vanilla entities resolve via `EntityType -> identifier`; host entities attach their client entity
  identifier component directly alongside `Motion`, `Age`, `SyncedData`, and optional `Living` /
  `Equipment` / properties (how the host chooses or replicates that identifier stays outside `mcrs`
  and leaves the Minecraft protocol unchanged).
- Make `ClientEntity` optional (`Option<&ClientEntity>`) across the render-record consumers — not
  only `assign_slots`, but also `write_ticks`, `write_layers`, `write_inputs`, and
  `RenderInputsQuery` / `RenderInputs` — so entities without a vanilla `EntityType` populate
  `TickRecord`, `CullRecord`, `StateRecord`, and `InputRecord` cleanly. When `ClientEntity` is
  absent, skip `EntityType` variant lookup, treat `on_fire` without vanilla type fire-immunity
  overrides, and use a fallback eye height; when `ClientEntity` is present, preserve the existing
  vanilla path unchanged.
- Migrate or scope `EntityAssets.variants` and `box_size` so custom identifiers work cleanly
  without requiring an `EntityType` entry (baked rest bounds already serve as `box_size`'s
  fallback).
- While `MAX_DEFINITIONS` and `MAX_ARRAYS` remain in force in Step 2 (until Step 3 lifts the caps):
  - Order vanilla (`minecraft:`) definitions before non-vanilla definitions **in `EntityPack`
    itself**, before `EntityLibrary::build` and index assignment, so `pack.entities[slot.definition]`
    and `library.definitions[slot.definition]` stay aligned at identical indices and
    `minecraft:pig`, `minecraft:frog`, and `minecraft:player` cannot be evicted by custom packs.
  - Apply the matching vanilla-first ordering to entity textures before
    `EntityLibrary::add_textures`, so custom namespaces that sort before `minecraft:` cannot
    exhaust `MAX_ARRAYS = 8` before vanilla textures are placed.
  - When a requested identifier is missing or truncated by `MAX_DEFINITIONS`, log once and skip
    slot assignment (never silently substitute another model).

### 3. Host input via Bedrock entity properties (`query.property`), not `variable.*`

**Required in #1403:** host-supplied entity values must not be a per-entity string map
(`EntityMolangVars::from([(name, value)])`).

**Proposed:**
- Keep `variable.*` (`VariableLayout` / `Variables`) strictly script-owned, exactly as
  `docs/molang.md` §5.1 states. Do **not** add dirty tracking inside `Variables` or let hosts write
  into script variable slots.
- Use Bedrock **entity properties** for values set by the owner of an entity:
  - A pack declares each property with its namespaced identifier (`ns:name`), type (`bool`, `int`,
    `float`, or `enum`), default value, and numeric range.
  - Molang animations and render controllers both read the property through
    `query.property('ns:name')` (already listed in `docs/spec/molang-queries.md`, returning
    `number or string`).
  - Because `QueryDeclaration` fixes one return type and `EntityQuery` is `Copy`, entity properties
    use a custom `QueryHost` wrapper (following the existing `BlockQueries` pattern for
    `query.block_state`) rather than extending `EntityQuery`. At compile time, each declared numeric
    or boolean property maps to a `QuerySlot` of rate `EntityTick` with pose input kind `tick`
    (`f32`), reusing the existing `cpu_queries` → `InputRecord.values` GPU path; enum properties
    retain Bedrock string-equality semantics on CPU (`render_controllers` / `ChannelClass::State`)
    or lower to integer ordinals when a pack declares an enum list. `cpu_queries` and
    `input_record` currently scan only clip expressions for numeric queries, so Step 2 extends that
    path to cover non-clip expressions (`initialize`, `pre_animation`, `scale`, `animate` weights)
    and string-valued properties where needed.
  - Scripts never write a property, so no write-precedence rule with `pre_animation` is needed, and
    render controllers read the exact same query value.
  - On the entity, property values live in a dedicated ECS component storing a dense column indexed
    by the load-resolved `PropertySlot` (no string lookup per frame). Bevy's own change detection —
    or a work queue when few entities change inside a large population — triggers both
    `write_inputs` (`InputRecord` upload for animation queries) and `write_layers` (`StateRecord`
    re-evaluation for render controllers selecting textures, geometries, or part visibility from
    `query.property('ns:name')`), including when no `SyncedData`, `Equipment`, or skin component
    changed.
- Reconcile the `InputRecord` size drift in `docs/molang.md` and `docs/entity-render.md` (16 slots /
  96 B vs actual `INPUT_VALUES = 32` / 160 B in `records.rs`) as part of Track A.1, and verify total
  slot headroom across `State` channels, `cpu_queries` (including properties), and script-owned
  variables.

### 4. `data`/`rules` CPU pose, render-format separation and two explicit query APIs (RFD 51)

**Required in #1403:** gameplay attachment queries ask for Bedrock `locators` (not bones), because
`mcrs_minecraft_entity_geometry` already reads them, and a renderer-only query is not acceptable
because servers need muzzle and attachment positions too.

**Proposed (zero new crates; split decided by meaning per RFD 2, "Architecture before metrics"):**
- **GPU records stay in the render layer.** `ModelRecord`, `BoneRecord`, `CuboidRecord`,
  `ExplicitFaceRecord`, and `CuboidRecords` (`gpu_record.rs`, `cuboid_records.rs`) are a render
  format, not game data. They move to the render layer (`mcrs_minecraft_entity_library` or another
  render crate), keeping `bytemuck` out of `crates/data/`. If moving those two files into
  `mcrs_minecraft_entity_library` (reaching 15/15 entries) later blocks Track B under
  `wide-directory`, raise that separately as a question about the rule or layout rather than
  distorting the data/render boundary.
- **Move pure CPU geometry and animation below `engine` and `render`** (RFD 51 reasons: *"A user
  takes a capability without the rest"* — backed by the external server's ballistics, barrel sweep,
  seat and armor-raycast consumer — and *"The cut keeps the direction of the layers"*):
  - `mcrs_minecraft_entity_model` (pure geometry only: `BakedGeometry`, `BakedBone`, `BakedCube`,
    `BakedFace`, `BakedLocator`, `BonePose`, `CuboidShape`, `BoxUv`, `VisibleBounds`, `Face`,
    `space` — 4 files, zero `bytemuck`) → `crates/data/entity/`;
  - `mcrs_minecraft_entity_geometry` → `crates/data/entity/` (10 files; depends only on `glam`,
    `entity_model`, and `mcrs_minecraft_pack_file` in `crates/data/registry/`);
  - `mcrs_minecraft_entity_animation` → `crates/rules/entity/` (10 files; depends only on `glam`,
    `entity_model`, `mcrs_minecraft_pack_file`, `mcrs_molang`, and `mcrs_molang_vm`).
- Remove `mcrs_minecraft_entity_animation`, `mcrs_minecraft_entity_geometry`, and
  `mcrs_minecraft_entity_model` from `NO_BEVY_OUTSIDE_LAYERS` in `xtask/src/checks.rs` once they sit
  inside `NO_BEVY_LAYER_DIRS`, and move the GPU-record tests in
  `mcrs_minecraft_entity_geometry/tests/it/{geometry_rules,parity}.rs` into `crates/render/` (since
  `xtask/src/layer_dependencies.rs` forbids `Data -> Render` even for `[dev-dependencies]`).
- Add `mcrs_minecraft_entity_animation` under the existing `kernel-caller` profile in
  `crates/profiles.json` (adding no new profile name, per RFD 51) to guard it against pulling in
  `bevy*`, `wgpu`, or `tokio`.
- Expose **two separate public query APIs** with explicit contracts (all coordinates are in model
  units = 1/16 block, internal `-X` handedness; callers apply `EntityAnimation::scale()` outside
  these helpers because `model_transforms` does not fold entity scale in):
  1. **Attachment-point query (locators only, never bones):**
     - `BakedGeometry::locator_index(&self, name: &str) -> Option<usize>` — ASCII
       case-insensitive lookup over `BakedGeometry::locators` (matching `push_locator`); returns
       `None` when no locator has that name.
     - `BakedGeometry::locator_transform(&self, bone_transforms: &[Affine3A], locator: usize) -> Option<Affine3A>`
       — placed on `BakedGeometry` (not `PoseBinding`) so rest-pose and geometry-only callers do
       not need a `Rig`. Takes the model-space bone transforms returned by
       `BakedGeometry::model_transforms` or `PoseBinding::model_transforms` and a locator index.
       Composes `bone_transforms[loc.bone]` with `loc.position` and `loc.rotation`. When
       `loc.ignore_inherited_scale` is true, normalizes the inherited linear basis axes
       (orthogonalizing shear from non-uniform parent scale and leaving the basis as identity if an
       axis has zero length, avoiding `NaN`), while keeping `loc.position` attached to the bone
       origin and leaving `loc.rotation` unscaled. Returns the model-space transform of the locator,
       or `None` if `locator` or `loc.bone` is out of bounds. All attachment points (muzzle, seat,
       optic) use this API and only locators.
  2. **Posed-geometry query (separate API for armor layers, multi-part hitboxes, destructible
     parts):**
     - `BakedGeometry::posed_cubes<'a>(&'a self, bone_transforms: &'a [Affine3A]) -> impl Iterator<Item = PosedCube> + 'a`
       yielding `PosedCube { cube: usize, bone: usize, transform: Affine3A, min: Vec3, max: Vec3 }`.
       `cube` is the index into `BakedGeometry::cubes`; `bone` is its owning bone index (skips
       entries whose `cube.bone >= bone_transforms.len()`; includes `never_render` bones so callers
       filter by `geometry.bones[bone].never_render` or detached subtrees as needed); `[min, max]`
       is the inflated box in unrotated bone-local internal space, applying the same per-axis clamp
       as `bake_cube` (`if lo > hi { let mid = (lo + hi) * 0.5; (mid, mid) }` so `[min, max]`
       matches `BakedFace::corners` on flat or negatively inflated cubes); and `transform` maps
       unrotated bone-local internal space to model space (`bone_transforms[cube.bone]` composed
       with the cube's local pivot and rotation). Callers guard `transform.inverse()` against
       singular zero-scale matrices before intersecting rays against `[min, max]`.
- Moving `Clip` into `crates/rules/` also creates the natural place for future CPU/server keyframe
  events (`sound_effects`, `particle_effects`, `timeline`) without another crate move (those events
  are out of scope here).

### 5. External render passes via extra views (Track B, after #1109)

**Required in #1403:** `EntityRenderState` and raw `EntityGpu` buffers stay private (`pub(crate)`).

**Proposed:**
- External passes (custom shadows, thermal overlays, outlines, decals) read posed entities through
  the extra-view path planned in `docs/entity-render.md` §10: reuse `bone_matrices` and rerun only
  `cull` and `expand` for the requested view.
- Expose that boundary only through the `ToRender` / `FromRender` types and WGSL-derived layouts of
  #1109 Steps 3 and 6.

### 6. Track B limits and mandatory measurements (after #1109)

**Required in #1403:** moving tables out of `var<uniform>` competes with WebGPU's 8-storage-buffer
stage budget and #1234. Per `docs/entity-render.md` §11, no size or path change merges without
measurements in the format of `docs/entity-render-budget.md`, including the web path.

Before Track B alters any buffer layout or cap, record before/after numbers on tiers `M`, `D`, and
`W` (covering `Full`, `Compatibility` `rgba32float` bone texture, and `Minimal` CPU batch VM, plus
a 128 MiB storage-binding adapter matching #1234 and `passes_fit` on `wasm32`) using a custom-rig
benchmark scene alongside vanilla S1:

1. **Packed static storage buffer + `POSE` binding consolidation** for `models`, `bones`,
   `variants`, `cuboids` and `cutout`: keeps `EXPAND` at 7 storage buffers, `DRAW` at 6 (3→1
   uniform), and needs one binding consolidated in `POSE` (8→9 before consolidation) to stay `<= 8`
   per stage.
2. **Sparse `(model, texture)` cutout indexing**, replacing the dense
   `textures × (cuboids + 2 * explicit_faces)` table (at least 4.72 MiB before vanilla, larger with
   explicit cuboids).
3. **Per-definition arena sizing** for `faces` and `bone_matrices`, replacing
   `full_rigs × arrays × max_lanes × 3 × 8` and `full_rigs × global_max_bones` (removing the `93×`+
   cap collapse when high-cube vehicles join vanilla mobs, and easing #1234).
4. **Lifting caps** justified by measurements: `MAX_DEFINITIONS = 16`, widening hideable masks
   beyond `HIDEABLE_ENTRIES = 16` (`StateRecord.flags: u32` and `LayerChoice::shown_parts: u64`
   both overflow at 68 parts), and revisiting `MAX_ARRAYS = 8` alongside `SKIN_SLOTS = 256` on
   WebGL2 (`max_texture_array_layers = 256`, where adding any custom 64×64 texture splits skins
   across two arrays and consumes 2 of 8 array slots). Replace silent truncation with explicit load
   diagnostics or errors. `CLIP_SLOTS = 4` and `INPUT_VALUES = 32` stay unchanged until a real pack
   overflows them.

### 7. Order, `#1300` prerequisite and vanilla invariance

**Required in #1403:** vanilla mobs must not change. Each code step includes before/after client
screenshots of vanilla mobs (`pig`, `frog`, `player`).

**Prerequisite (outside RFD 66):** **#1300** (overlay resource packs with `read_directory` /
`is_directory` merging, open PR #1380, owned by `HRM6996`) is a prerequisite for Step 2, not part of
this RFD.

1. **In parallel now (no RFD gate):**
   - **Track A.1** (approved in #1403, owned by `HRM6996`): script-owned `PureInput::Variable`,
     per-channel `ChannelClass::State` fallback in `InputRecord`, `start_delay` / `loop_delay`
     support, and reconciling the `INPUT_VALUES` doc drift (16 vs 32). Does not touch
     `gpu_layouts.rs`, `counts_readback.rs`, or the upload path.
   - **#1300** (overlay resource-pack directory merging, PR #1380, owned by `HRM6996`).
2. **Step 1 (after RFD 66 is `published`; independent of #1300):** move pure `entity_model` (baked
   geometry only), `entity_geometry`, and `entity_animation` to `crates/data/entity/` and
   `crates/rules/entity/`; move `gpu_record.rs` and `cuboid_records.rs` into the render layer and
   move the GPU-record tests in `entity_geometry/tests/it/{geometry_rules,parity}.rs` into
   `crates/render/`; update `NO_BEVY_OUTSIDE_LAYERS`; add `mcrs_minecraft_entity_animation` under
   the existing `kernel-caller` profile in `crates/profiles.json`; add the `BakedGeometry` locator
   and posed-cube APIs; and separate server-usable CPU pack loading from `render_controllers` per
   Open question 2.
3. **Step 2 (after both Step 1 and #1300 merge):** unify resource-pack loading for entity packs,
   remove `EntityPack::repository()` / `build.rs` embed, key `EntityAssets` by client entity
   identifier (making `ClientEntity` optional across `assign_slots`, `write_ticks`, `write_layers`,
   `write_inputs`, and `RenderInputsQuery` / `RenderInputs`), order vanilla definitions ahead of
   custom ones in `EntityPack` (keeping `pack.entities` and `library.definitions` indices aligned
   under `MAX_DEFINITIONS`) and vanilla textures ahead of custom ones before
   `EntityLibrary::add_textures` (under `MAX_ARRAYS = 8`), and add Bedrock entity properties
   (`query.property('ns:name')`) backed by an ECS component whose change detection (or work queue)
   triggers both `write_inputs` and `write_layers`.
4. **Step 3 (after #1109 Steps 3 & 6 + budget measurements):** Track B static-table packing, sparse
   cutout, per-definition sizing (#1234), lifted caps, and the extra-view API.

## Options

### Host-supplied entity inputs: entity properties vs writes to `variable.*`

| Criterion | Bedrock entity properties (`query.property('ns:name')`) | Host writes to `Variables` (`variable.*`) with dirty tracking |
|---|---|---|
| Conflict with `pre_animation` | None — scripts never write properties | Same slot written by host and `pre_animation` each frame; needs a write-precedence rule |
| Render controllers | Read the exact same `query.property` slot | Invisible to `Rig.layout` when referenced only in render controllers |
| Change tracking | Uses Bevy ECS change detection (or a work queue) on the property component | Duplicates dirty bits inside Bevy-free `Variables` |
| Fit with `docs/molang.md` §5.1 | Keeps `variable.*` script-only as specified | Changes the contract of `variable.*` |
| Existing GPU path | `EntityTick` numeric query slots with pose input kind `tick` already flow through `cpu_queries` → `InputRecord` for clip expressions (extended to non-clip expressions in Step 2) | Requires a new host-write dirty path alongside `cpu_queries` |

**Proposed choice:** Bedrock entity properties (`query.property('ns:name')`).

### Other options considered

- **Keep external models in a separate client/server stack (status quo).** Rejected: forces every
  host to duplicate Bedrock parsing, animation evaluation, culling, and G-buffer packing while
  forfeiting GPU posing and indirect batching.
- **Add `app.add_entity_pack`, a per-entity variable map, and a renderer-only bone query (original
  #1403 draft).** Rejected in #1403: creates a second pack loader, adds map lookups on every
  entity, hides socket queries from the server, and breaks encapsulation of `EntityRenderState`.
- **Keep GPU record structs (`gpu_record.rs`, `cuboid_records.rs`) in `crates/data/entity/` to avoid
  filling `entity_library/src` to 15/15.** Rejected per RFD 2 ("Architecture before metrics"): GPU
  records are a render format, not game data, and a file count must not decide a layer cut.
- **Duplicate a minimal CPU pose parser inside external servers.** Rejected: two parsers drift on
  rotation signs, `ignore_inherited_scale`, and parent inheritance.
- **Wait for all of #1109 before Track A.** Rejected: Track A.1 and the `data`/`rules`, pack,
  identifier, and property work do not touch `gpu_layouts.rs`, `counts_readback.rs`, or the upload
  path.
- **One resource-pack layer, entity properties, identifier key, `data`/`rules` CPU pose with
  separate locator and posed-cube APIs, and measured Track B after #1109 (this RFD).** Proposed
  direction.

## Open questions

1. **Pack path layout:** should entity packs inside a resource-pack namespace live under
   `<namespace>/entity/{entity,animations,geometry,render_controllers}/` (matching `assets/mcrs/entity/`
   and `block_entity_model.rs`'s `GEOMETRY_DIRECTORY = "mcrs/entity/geometry"`, keeping the
   `geometry/block/` exclusion), or directly under
   `<namespace>/{entity,animations,geometry,render_controllers}/`?
   *Recommendation:* keep `<namespace>/entity/...` so existing `mcrs/entity` assets and block entity
   models need no path churn.
2. **Server pack loader vs `mcrs_minecraft_render_controller`:** `EntityPack::load` compiles
   `render_controllers` (currently in `crates/render/world/`, though it has zero GPU or Bevy deps).
   Should a CPU-only loader (`.entity.json`, `.geo.json`, `.animation.json`) live in
   `mcrs_minecraft_entity_animation` (adding a normal dep on `entity_geometry`), or should
   `mcrs_minecraft_render_controller` also move down below `render`?
   *Recommendation:* keep a small CPU pack loader in `mcrs_minecraft_entity_animation` (servers do
   not need render controllers) and compose render controllers inside `entity_library`.

## What would reopen this

- GPU measurements for Track B showing that packing static tables into storage and consolidating
  `POSE` bindings regresses frame time on tier `M` or `W`, or fails `passes_fit` on WebGPU.
- A host requirement that `EntityLibrary` must stream or mutate definitions dynamically per frame
  rather than rebuilding on resource-pack reload.
- Proof that `EntityType` → identifier lookup introduces measurable cost on `assign_slots` (entity
  spawn) or reload paths.
- A real pack needing more than `INPUT_VALUES = 32` slots once entity properties share the
  `InputRecord` alongside `State` channels and `cpu_queries`.

## Not in scope

- #1296 (hiding an entity model in the world view and reading player skin pixels).
- #1298 (scene depth view after `WorldPass::Entities` and per-pass GPU timestamps).
- #1300 itself (overlay resource-pack directory merging; prerequisite to Step 2).
- Client host overrides (#1293 camera, #1294 input suppression/remapping, #1295 movement
  modifiers) — to be proposed in a separate RFD per #1403.
- Non-entity holders (`GeoBlockRenderer`, `GeoItemRenderer`, attached child-model hierarchy).
- `animation_controllers/` state machines and keyframe events (`sound_effects`,
  `particle_effects`, `timeline`).
- Bedrock `poly_mesh` import and new PBR G-buffer formats.
- Any game-specific vehicle, weapon, or gameplay logic in `mcrs`.

## Objections

These objections come from a fresh independent review pass against the `discussion` draft at
commit `7d28aa00ce`.

1. **`query.property` couples gameplay state to asset schemas and fights the `f32`-only GPU path.**
   Requiring packs to declare every host-driven property with type, range, and default plus
   handling Bedrock's `number or string` return type needs a custom `QueryHost` wrapper (like
   `BlockQueries`), extending `cpu_queries` beyond clip expressions, and either enum-ordinal
   lowering or CPU fallback for string queries. *Answered in §3; the extra machinery stands as
   deliberate cost in exchange for avoiding `variable.*` write conflicts and matching Bedrock.*
2. **The locators-only rule mismatches the RFD's own RFD 51 evidence corpus.**
   The measured corpus defines **0 / 151** Bedrock `"locators"` entries and uses named socket bones
   today. *It stands as a one-time asset migration on the external host; `mcrs` keeps locators and
   posed-cube geometry queries strictly separate per §4.*
3. **Track B lists goals without yet proving all limits fit together on WebGPU and WebGL2.**
   `POSE` grows from 8 to 9 storage buffers before consolidation, `fitting_capacities` still
   multiplies `arrays × max_lanes`, WebGL2's 256-layer cap collides with `SKIN_SLOTS = 256` and
   `MAX_ARRAYS = 8`, and 68 hideable parts overflow both `StateRecord.flags: u32` and
   `LayerChoice::shown_parts: u64`. *It stands as a hard gate on Step 3 (§6).*
4. **Zero-new-crates leaves `mcrs_minecraft_entity_library/src/` at 15/15 and relocates
   `entity_geometry`'s GPU-record tests.**
   Adding `gpu_record.rs` and `cuboid_records.rs` fills `entity_library/src/` to 15/15 with no
   headroom for Track B, and `Data -> Render` forbids keeping `geometry_rules.rs` / `parity.rs`
   dev-dependencies inside `crates/data/`. *Answered per RFD 2 in §4: the data/render boundary is
   decided by meaning; if 15/15 blocks Track B later, it will be raised against the rule/layout
   directly.*
5. **Monolithic `EntityPack` / `ResourceSet` loading couples all hosts to #1300 overlay semantics
   and full rebuilds.**
   Removing `EntityPack::repository()` and loading solely through `AssetSourceId::Default` + #1300
   leaves no dynamic single-model swap without rebuilding textures, cutout bytes, and GPU buffers.
   *It stands as an explicit trade-off favoring one resource-pack mechanism over a second loader.*
6. **Web bundle size and remaining `EntityType` / namespace assumptions are unmeasured.**
   The external corpus is 34.75 MiB raw (no `web_assets.bin` / download budget analysis),
   `EntityAssets.variants` and `box_size`/`baby_scale` still reference `EntityType`, and
   `texture_identifier` silently prefixes bare paths with `minecraft:`. *It stands for Step 2 and
   Track B measurements.*

## References

- Issue #1403 (acceptance as RFD 66 and the seven review points).
- RFD 1 (`docs/rfd/0001-requests-for-discussion.md`).
- RFD 2 (`docs/rfd/0002-mission-principles-values.md`).
- RFD 51 (`docs/rfd/0051-crate-boundaries.md`).
- `docs/molang.md` (§5.1 variable layout, §10.1–10.2 GPU channels and pose inputs).
- `docs/entity-render.md` (§4.5 input record, §5.5 shading, §6 execution paths, §10 deferred extra
  views, §11 rejected choices).
- `docs/entity-render-budget.md` (§1–2 shapes, bytes and tier model).
- `docs/spec/molang-queries.md` (`query.property`).
- Issues #1109, #1234, #1296, #1300 (PR #1380).
