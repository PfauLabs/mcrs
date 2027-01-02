# RFD 27: Cut the physics kernel into eight crates

- Authors: andreypfau
- State: published
- Labels: crate, physics

This RFD gives the design that closes the `wide-directory` finding of `mcrs_minecraft_physics`.
It is step 6 of section "The order" of RFD 26. The crate becomes eight crates and one fixtures
crate. Each new crate has at most 15 entries, a real witness for each pair, and no finding of
`shallow-module`. No lint exception is necessary. Read this RFD before you split the crate, move
one of its files, or add a file to one of the new crates.

The state is published. Section "Determination" records the five rulings. Names in this RFD drop
the prefix `mcrs_minecraft_`.

**Superseded in part**: the crate `mcrs_minecraft_body_grid`, `BodyGrid` and `TileBodies` no longer
exist. The push, `PushRow` (earlier `GridRow`) and `PushFlags` (earlier `GridFlags`) are in
`mcrs_minecraft_collision_query`. See [RFD 58](0058-entity-physics-pass.md), "The push neighbours".
The server part of a player (`server_part`, `server_jump`, `ServerCopy`) and the limit of a piston
move (`limit_piston`, `PistonSums`) no longer exist, because no production code called them. The
query `query_colliders` and its types `SourcedCollider`, `ColliderSource`, `EntityCollider` and
`QueryVariant` are also deleted.
Determination 1 and the section "Three items have no production caller" are superseded.

## Problem

`physics` has 79 files in `src/`. The lint counts 75 entries, because a feature gates four
modules. The limit of RFD 14 is 15. The baseline `.deslop-please.allow` holds the line of this
crate.

RFD 26 gives the direction: five parts, with witnesses that exist today. Three facts make the
direction incomplete.

- The count does not give the number of crates. 67 files go to the new crates after step 1, and
  five crates can hold them. But no set of five parts has a witness for each pair and passes
  `shallow-module`. Section "Options not chosen" gives the checks.
- A crate that holds only the state types shows more functions than it hides. The lint
  `shallow-module` reports it.
- A cut between two kernels makes each crate-private item that crosses the cut public. A public
  item of layer 4 is a commitment to users.

Thus the cut table needs three checks together: the count, the witness for each pair, and the
result of `shallow-module` for each part.

## What is known

The author read the facts on the branch `deslop` at commit `155b6557f`. Each `cargo` command ran
with `CARGO_BUILD_RUSTC_WORKSPACE_WRAPPER=` in the environment.

### The counts

| Fact | Value | Command |
|---|---|---|
| Files in `src/` | 79 | `ls crates/rules/entity/mcrs_minecraft_physics/src \| wc -l` |
| Entries by the lint | 75 | `deslop-please mcrs_minecraft_physics --lang rust --json` |
| Modules behind the feature `testing` | 4 | `grep -n -A1 'cfg(feature' src/lib.rs` |
| Crates with a normal dependency | 22 | `grep -rl '^mcrs_minecraft_physics\b' --include=Cargo.toml crates` |
| Functions that the lint counts | 226 | the scratch copy of the lint, see "The method of the lint counts" |
| Functions that the crate shows today | 51 | the same |

The four gated modules are `movement_speeds`, `recorded_ticks`, `test_fixture` and `test_world`.
The file `body_view.rs` also holds the gated type `ListedBodies`.

### The users

The author read the `use` lines of each `src/` outside test code. Then the author added the
crates above each user, from `cargo metadata` with normal dependencies only. Six crates decide
the witnesses.

| Crate | Items of `physics` in its `src/` | Other users of `physics` in its tree |
|---|---|---|
| `item_entity` | `Aabb` | none |
| `collision_table` | the shapes, the block tables, `CollisionWorld`, `SectionMasks`, `WorldBorder` | none |
| `pathfind` | the items above, and `intersects`, `QueryEntity`, `EntityCollider`, `NoBodies`, `Tables`, `View` | none |
| `engine_player` | `PlayerState`, `Teleport`, `Relative`, `apply_teleport`, `Orientation`, `CORPSE_REMOVAL_TICKS` | none |
| `engine_entity_motion` | `tick_entity`, `EntityState`, `BodyGrid`, `TileBodies`, `push_entity` and their types; no item of the player tick | none |
| `client_world` | `tick_player`, `PlayerInput`, `PlayerState`, `Teleport`; no item of the body grid and no push | `collision_table` |

`falling_block` names only `block_at`. `move_predict` names the player tick, `push_axis` and
`MIN_PUSH_DISTANCE`.

### Three items have no production caller

**Superseded**: the repository keeps no code without a production caller. The three items are
deleted. The specification keeps their rules.

`server_part` with `server_jump`, `ColliderEnds`, and `limit_piston` with `PistonSums` have
callers only in `tests/it`. `docs/physics-architecture.md` plans a caller for each of them:
section 8.6 for the server part of a player, section 6.2 for `ColliderEnds`. The specification
`docs/spec/entity-physics.md` gives the rule of each. Thus they are not speculative code, and
this RFD keeps them.

### The owner of the server part

`server_part.rs` holds `ServerCopy`, `server_part` and `server_jump`. Together they change the
velocity of the copy of a player on the server, in the order of PHY-CMP-023. The concept is the
server copy of a player, not the motion of a player.

- `docs/spec/movement-checks.md` reads this velocity in MVC-VAN-008 and MVC-VAN-009. Its table
  of layers puts both rules in L2: "the velocity of the copy of the player, which reads blocks".
- Section 8.7 of `docs/physics-architecture.md` puts L2 in `move_predict`. Section 8.6 puts the
  jump of the copy (`server_jump`) in `predict`, the pass of `move_predict`.
- `move_validate` holds L0 and L1. It is a crate of layer 3 and reads no world. The server part
  reads blocks and the body grid of layer 4. Thus `move_validate` cannot own it.
- `move_predict` names `tick_player`, `push_axis` and `MIN_PUSH_DISTANCE` today. Thus it already
  depends on the player tick and on the push.
- No crate depends on `move_predict`. Thus no tree of a witness changes when it holds the file.
- Section 9 of `docs/physics-architecture.md` lists `server_part` in the API of the kernel. That
  line is the plan of the first design, not a rule. It changes in step 10.

### The edges that fix the order of the parts

- `collider.rs` uses the cell grid, the grid lines and two private functions of `shape.rs`. It
  also reads `CollisionTable`. Thus a cut between the shapes and the table makes seven private
  items of the shapes public.
- `body_view.rs` names `GridRow`. `query.rs` and `resolve.rs` name `BodyView`. Thus the grid row
  types are below the queries.
- `push.rs` reads two buffers of `Scratch`. `grid_row_of.rs` reads `EntityState`. Thus the body
  grid is above the queries and above the entity state.
- `motion_row.rs` and `stuck_ignore.rs` name `InsideEffect`, which `collision_table.rs` holds in
  each state. Thus the state types depend on the crate of the table.
- `server_part.rs` calls `push_entity`, two private functions of `tick_player.rs`, and three
  private items of the entity tick. It is the only file of `physics` that names both the push
  and the player tick.

### The method of the lint counts

The JSON of `deslop-please` holds counts only for a crate with a finding. Thus the author used a
scratch copy of `deslop-please` 0.2.0 that prints the counts of each module that
`src/lint/shallow.rs` judges. RFD 23 used the same method. The copy reports
`mcrs_minecraft_gui_primitives` with 23 shown functions, 14 hidden functions and 15 things. The
JSON of the installed lint gives the same numbers.

The lint judges a crate and a module with child modules by one rule. Thus the author put the
files of each part in one module directory of a scratch tree, and changed only the paths. The
scratch tree is not in a commit. The lint then reports each part as it reports a crate. The
numbers are exact for the code of today. They are an estimate for the new crates, for two
reasons. An accessor that a cut adds is a wrapper, and the lint does not count a wrapper. The
run with the feature `testing` gave the same numbers for each part, so the lint did not count
the calls of the fixture modules. In a fixtures crate, such a call can count as shown.

A crate is shallow when three conditions are true together: it shows more than 7 functions, one
of its lists is longer than 7, and it hides no more functions than it shows.

### Placement

Step 1 of RFD 26 comes first. Determination 9 of RFD 14 moves four types.

| File | Lines | Moves into | Reason |
|---|---|---|---|
| `keys.rs` | 11 | `tick_player.rs` | Only `tick_player.rs` takes `Keys` as a parameter. |
| `player_facts.rs` | 26 | `tick_player.rs` | Only `tick_player.rs` takes `PlayerFacts` as a parameter. |
| `tick_outcome.rs` | 6 | `tick_entity.rs` | Only `tick_entity.rs` returns `TickOutcome`. |
| `sourced_collider.rs` | 18 | `query.rs` | Only `query.rs` writes `SourcedCollider` into a result. |
| `edge_back_off.rs` | 83 | `move_body.rs` | Only `move_body.rs` calls `back_off` and names `Edge` (determination 22). |
| `push_out.rs` | 132 | `tick_player.rs` | Only `tick_player.rs` calls `push_out_of_blocks` (determination 22). |

Determination 22 of RFD 14 moves a function that one file calls into that file. It also applies
to a crate-private procedure with private helpers and types: the helpers and the types go with
it. No rule of RFD 14 blocks the two moves. Neither move adds an edge between files, so it makes
no `module-cycle` (determination 20). Determination 20 also says that a file size gives no bound.
These files stay.

| File | Reason |
|---|---|
| `tables.rs` | `view.rs` holds `Tables` in a field only (determination 17). `Tables` has an `impl` block (determination 21). |
| `sprint_speed.rs` | `player_state.rs` holds `SprintSpeed` in a field only. The type has a `Default` that a person wrote. |
| `tile_bodies.rs` | `body_grid.rs` holds `TileBodies` in a field only. The type has an `impl` block. |
| `collide.rs`, `open_air.rs`, `select_pose.rs` | The function is `pub` in `lib.rs`. It is the primary item of its file (determination 22). |

Determination 19 moves the four gated modules and `ListedBodies` out of `src/`. Eight crates name
the feature `testing` in a dev-dependency, and `engine_physics` passes it on from its own feature
`testing`. `docs/crates.md` names no fixtures crate for physics. Thus the fixtures need a new
crate.

After step 1 the crate has 68 files and `lib.rs`. 67 files go to the eight crates, and
`server_part.rs` goes to `move_predict`.

## Determination

The maintainer delegated the design decisions of this work to the coordinator. On 2026-12-07 the
coordinator gave the rules of these five points: a place by concept and a witness for each pair
for the server part, determination 22 of RFD 14, `no_std` or a named dependency for each crate,
the new directory, and a check of `motion_state` as a vocabulary. The author applied the rules
and proposes the results of points 1, 3 and 5. The author finds no point that needs a further
ruling. The points settle the four open questions of the first text.

1. (Superseded: the file is deleted.) **`server_part.rs` goes to `move_predict`.** The file is the server part of the copy of a
   player. The movement checks with a world (L2) read that copy, and `move_predict` holds L2.
   `move_predict` already depends on the player tick and on the push, and no crate depends on
   `move_predict`. Thus each pair keeps its witness. `move_predict` goes from 11 to 12 entries.
   No crate of one file is made.
2. **Determination 22 of RFD 14 moves `back_off` and `push_out_of_blocks`.** `back_off` and
   `Edge` go into `move_body.rs`. `push_out_of_blocks` goes into `tick_player.rs`. Each private
   helper and type goes with its procedure. `collision_query` has 12 entries, `entity_tick` has
   15 entries, and `player_tick` has 4 entries.
3. **Each crate states `no_std` or the dependency that forbids it.** `collision_shape` and
   `motion_state` start as `#![no_std]` with `alloc`. The other six crates use `std`, and
   section "The standard library" names the dependency of each.
4. **The eight crates go to the new sub-group directory `crates/rules/physics`.**
   `collision_table` and `move_predict` stay in `crates/rules/entity`.
5. **`motion_state` is a vocabulary of value types.** Each function that it shows is a
   constructor or a property of its own type. No function belongs to a type of another crate.
   Determination 2 of RFD 23 keeps a property on its type. The crate shows 7 things, and the
   lint passes.

**Superseded in part** (determinations 3 and 5): `motion_state` is not `no_std`. It holds
`Rotation`, which is the limited form of `Look`, and the crate of `Look` needs `std`.

## Proposal

### The crates

Each crate is a rules crate of layer 4 without Bevy. The eight crates go to the new sub-group
directory `crates/rules/physics/` (determination 4). The numbers of the lint come from the
method above. The author measured the rows of `collision_query`, `entity_tick` and `player_tick`
again at commit `525c179d9`, with the moves of determination 2.

| Crate | Entries | Shown | Hidden | Longest list | Lint |
|---|---|---|---|---|---|
| `collision_shape` | 15 | 26 | 40 | `Aabb`, 9 | passes: it hides more than it shows |
| `collision_world` | 9 | 10 | 19 | 12 things | passes: it hides more than it shows |
| `collision_query` | 12 | 7 | 8 | 11 things | passes: it shows at most 7 functions |
| `motion_state` | 10 | 11 | 3 | 7 things; `MotionRow`, 5 | passes: no list is longer than 7 |
| `player_motion_state` | 4 | 4 | 1 | 3 things | passes: it shows at most 7 functions |
| `entity_tick` | 15 | 14 | 33 | 19 things | passes: it hides more than it shows |
| `body_grid` | 6 | 7 | 15 | 6 things | passes: it shows at most 7 functions |
| `player_tick` | 4 | 5 | 21 | 8 things | passes: it shows at most 7 functions |

The entries include `lib.rs`. `server_part.rs` is in none of the eight crates (determination 1).

**`mcrs_minecraft_collision_shape`.** Boxes, voxel shapes, colliders and the collision table of
the block states.

- Files: `aabb`, `axis`, `tolerance`, `cell_grid`, `grid_lines`, `shape`, `collider`,
  `collision_table`, `collision_table_builder`, `inside_shape`, `inside_effect`, `block_flags`,
  `block_motion`, `path_type`.
- Public items: `Aabb`, `Axis`, `Shape`, `Collider`, `BorderRegion`, `CollisionTable`,
  `ShapeClass`, `ShapeId`, `StateCollision`, `CollisionTableBuilder`, `ContextShape`, `StateSpec`,
  `InsideShape`, `InsideBoxes`, `BoxRange`, `InsideEffect`, `BlockFlags`, `BlockMotion`, `PathType`.
- Dependencies: `glam` with the feature `nostd-libm`, `bitflags`, `mcrs_voxel`, `libm`.
- Witness: `item_entity` builds with this crate and with no other part.

**`mcrs_minecraft_collision_world`.** How a kernel reads the blocks of a world, and the queries
that read only blocks.

- Files: `collision_world`, `section_masks`, `world_border`, `block_overlay`, `block_scan`,
  `query_entity`, `support`, `sight_ray`.
- Public items: `CollisionWorld`, `CollisionSection`, `SectionLookup`, `SectionMasks`,
  `WorldBorder`, `BlockOverlay`, `OverlaySection`, `QueryEntity`, `QueryVariant`, `block_at`,
  `floor_block`, `offset_block`, `EFFECT_OFFSET`, `MOVEMENT_OFFSET`, `SUPPORT_OFFSET`,
  `sight_clear`.
- Dependencies: `collision_shape`, `glam`, `rustc-hash`, `mcrs_voxel`, `entity_key`.
- Witness: `collision_table` builds with this crate and without `collision_query`.

**`mcrs_minecraft_collision_query`.** How a kernel reads the bodies of a world, and the queries
and the move resolution over blocks and bodies.

- Files: `body_view`, `grid_row`, `grid_flags`, `push_targets`, `team_slot`, `scratch`, `tables`,
  `view`, `query`, `collide`, `resolve`.
- Public items: `BodyView`, `NoBodies`, `EntityCollider`, `GridRow`, `GridFlags`, `PushTargets`,
  `TeamSlot`, `CollisionRule`, `Scratch`, `Tables`, `View`, `query_colliders`, `intersects`,
  `SourcedCollider`, `ColliderSource`, `collide`, `resolve`, `Probe`, `Resolved`, `StepUp`.
- Dependencies: `collision_shape`, `collision_world`, `glam`, `bitflags`, `mcrs_voxel`,
  `entity_key`.
- Witness: `pathfind` builds with this crate and without each crate above it.
- `BodyView` and its one empty host `NoBodies` stay in one crate, as `AGENTS.md` says.

**`mcrs_minecraft_motion_state`.** The motion values of an entity that a host stores. It is a
vocabulary of value types, as `mcrs_voxel` is (determination 5).

- Files: `body`, `move_flags`, `category`, `living`, `motion_attributes`, `motion_effects`,
  `motion_row`, `orientation`, `stuck_ignore`.
- Public items: `Body`, `MoveFlags`, `Category`, `Living`, `MoveInput`, `Steering`, `Travel`,
  `CORPSE_REMOVAL_TICKS`, `MotionAttributes`, `MotionEffects`, `MotionRow`, `Orientation`,
  `StuckIgnore`.
- Dependencies: `collision_shape` (for `InsideEffect`), `glam` with the feature `nostd-libm`,
  `mcrs_voxel`, `pose`.
- Witness: `engine_player` builds with this crate and without `entity_tick`.
- It shows 11 functions and hides 3. Each shown function is a constructor of its type, for
  example a preset of `MotionRow`, or a property of its type, for example `Category::is_living`.
  The lint passes, because the list of shown things has 7 entries and the limit is 7.

**Superseded in part**: `motion_state` now also holds `Transform`, `Rotation`, `Velocity`,
`FallDistance` and `BodyRotation`, so that a rules crate reads them without the engine.
`Rotation` holds a `Look` of `core` within the pitch limit. The crate thus depends on `core`
without a feature, and it uses `std`. The conversions between `Rotation` and `Look` are an
exception to determination 5.

**`mcrs_minecraft_player_motion_state`.** The motion state of a player and the teleport rule.

- Files: `player_state`, `sprint_speed`, `teleport`.
- Public items: `PlayerState`, `ItemUse`, `SprintSpeed`, `Teleport`, `Relative`, `apply_teleport`.
- Dependencies: `motion_state`, `collision_world` (for `QueryEntity`), `glam`, `bitflags`,
  `entity_key`, `pose`, `trig`.
- Witness: `engine_entity_motion` builds with `motion_state` and without this crate.
  `engine_player` builds with this crate and without `player_tick`.
- Determination 24 of RFD 14 allows this small crate: five crates share it, and it holds one
  model.

**`mcrs_minecraft_entity_tick`.** The move procedure, the travel step, the block effects and the
tick of an entity that is not a player.

- Files: `move_body`, `move_outcome`, `mover`, `mover_kind`, `side`, `piston_limit`,
  `block_action`, `block_effects`, `travel`, `open_air`, `tick_entity`, `rest`, `entity_state`,
  `move_path`.
- Public items: `move_body`, `MoveOutcome`, `ClippedAxes`, `Mover`, `Physics`, `MoverKind`, `Side`,
  `limit_piston`, `PistonSums`, `BlockAction`, `in_open_air`, `tick_entity`, `TickOutcome`, `Rest`,
  `same_bits`, `EntityState`, `MovePath`.
- Dependencies: `collision_shape`, `collision_world`, `collision_query`, `motion_state`, `glam`,
  `mcrs_voxel`, `entity_key`, `pose`, `trig`.
- Witness: `engine_entity_motion` builds with this crate and without `player_tick`.
  `client_world` builds with this crate and without `body_grid`.

**`mcrs_minecraft_body_grid`.** The grid of the bodies of a dimension and the push between
entities.

- Files: `tile_bodies`, `body_grid`, `collider_ends`, `push`, `grid_row_of`.
- Public items: `BodyGrid`, `TileBodies`, `ColliderEnds`, `grid_row`, `push_entity`,
  `push_vector`, `push_axis`, `pushes`, `PushRules`, `PushOutcome`, `CROWD_DAMAGE`,
  `MIN_PUSH_DISTANCE`.
- Dependencies: `collision_shape`, `collision_world`, `collision_query`, `motion_state`,
  `entity_tick`, `glam`, `rustc-hash`, `entity_key`. The feature `bevy` adds `bevy_ecs` for the
  derive of `BodyGrid`.
- Witness: `engine_entity_motion` builds with this crate and without `player_tick`.

**`mcrs_minecraft_player_tick`.** The tick of a player, the pose selection and the observed
velocity.

- Files: `tick_player`, `select_pose`, `observed_velocity`.
- Public items: `tick_player`, `PlayerInput`, `Keys`, `PlayerFacts`, `select_pose`, `PoseInputs`,
  `observed_velocity`, `Observation`, `VelocityCandidates`.
- Dependencies: each crate above except `body_grid`, and `glam`, `mcrs_voxel`, `entity_key`,
  `pose`, `trig`.
- Witness: `client_world` and `move_predict` are its users. `client_world` builds with this crate
  and without `body_grid`.

**`server_part.rs` in `move_predict`.** The file keeps its three items. `move_predict` names
them in its `lib.rs`, and the cases of `server_part` move to its `tests/it`. The file adds no
dependency to `move_predict`.

**`mcrs_minecraft_physics_fixtures`.** The test world, the test blocks, the kernel fixture, the
listed bodies and the state of a recorded player tick.

- Files: `test_world`, `test_fixture`, `recorded_ticks`, `movement_speeds`, and the new file
  `listed_bodies` for the type that leaves `body_view.rs`. Six entries.
- Dependencies: the crates above that its types name, and `entity`, `attribute_key`, `resource`.
  These three leave the manifest of the kernel.
- It is a fixtures crate, not a production crate. It goes to `tools/`, as `AGENTS.md` says and as
  determination 1 of RFD 17 did for `mob_fixtures`. `tools/` has 11 Rust crates today. A scratch
  directory with one Rust file under `tools/` gave no finding of `wide-directory`.
- The feature `testing` of `physics` ends. Each of the eight dev-dependencies names this crate.
  The feature `testing` of `engine_physics` names it as an optional dependency.

### The edges

Each line gives one crate and the parts that it depends on.

| Crate | Depends on |
|---|---|
| `collision_shape` | no part |
| `collision_world` | `collision_shape` |
| `collision_query` | `collision_shape`, `collision_world` |
| `motion_state` | `collision_shape` |
| `player_motion_state` | `motion_state`, `collision_world` |
| `entity_tick` | `collision_shape`, `collision_world`, `collision_query`, `motion_state` |
| `body_grid` | `entity_tick` and each part that `entity_tick` depends on |
| `player_tick` | `entity_tick`, `player_motion_state` and each part that they depend on |

`body_grid` and `player_tick` have no edge between them.

### The witness for each pair

Determination 15 of RFD 14 asks for a witness for each of the 28 pairs. Each witness is a
production crate. The first column is the crate that it builds with. Its tree does not hold the
crates of the second column.

| Witness | Builds with | Builds without |
|---|---|---|
| `item_entity` | `collision_shape` | each other part (7 pairs) |
| `collision_table` | `collision_world` | `collision_query`, `motion_state`, `player_motion_state`, `entity_tick`, `body_grid`, `player_tick` (6 pairs) |
| `pathfind` | `collision_query` | `motion_state`, `player_motion_state`, `entity_tick`, `body_grid`, `player_tick` (5 pairs) |
| `engine_player` | `motion_state` | `entity_tick`, `body_grid`, `player_tick` (3 pairs) |
| `engine_entity_motion` | `motion_state` | `player_motion_state` (1 pair) |
| `engine_player` | `player_motion_state` | `entity_tick`, `body_grid`, `player_tick` (3 pairs) |
| `client_world` | `entity_tick` | `body_grid` (1 pair) |
| `engine_entity_motion` | `entity_tick` | `player_tick` (1 pair) |
| `engine_entity_motion` | `body_grid` | `player_tick` (1 pair) |

The check before the cut is the item list of section "The users". The check after the cut is
`cargo tree -i <crate> -e normal --prefix none | cut -d' ' -f1 | sort -u` for each part. The
witness is in the list of the first crate and not in the list of the second crate.

Three pairs have one witness family only.

- `collision_shape` against `collision_world`: only `item_entity`.
- `entity_tick` against `body_grid`: only `client_world` and the two client crates above it.
- `collision_query` against `entity_tick`: only `pathfind`, which no crate uses yet.

No profile of RFD 26 is necessary. Thus this RFD adds no row to the profile check.

### The items that become public

A cut makes a crate-private item public when a file of an upper crate uses it. This is the cost
of the design.

| Crate | Items | Upper crates that use them |
|---|---|---|
| `collision_shape` | the constants `COLLISION`, `CLIP`, `SUPPORT_DEPTH`; `Shape::any_box`; accessors for the shape ids `scaffolding_bottom`, `powder_snow_deep` and the box range `powder_snow_deep_inside` of `CollisionTable` | each crate above |
| `collision_world` | `ShapeContext` with 3 fields, `scan`, `any_section`, `entity_shape`, `state_at`, `find_support`, `Support` with 2 fields | `collision_query`, `entity_tick`, `player_tick` |
| `collision_query` | the fields `entities`, `neighbours` and `ranked` of `Scratch`; `entity_colliders` | `entity_tick`, `body_grid`, `player_tick` |
| `player_motion_state` | `PlayerState::query_entity` | `player_tick` |
| `entity_tick` | `block_effects::apply`, `EffectContext` with 8 fields, `travel`, `TravelInput` with 11 fields, `Climb`, `climbable`, `effective_gravity`, `ground_friction`, `modifier`, `speed_factor`, `offset_block` of `move_body.rs`, `jump`, `applied_dy` | `player_tick`; `move_predict` for `jump`, `block_effects::apply` and `EffectContext` |
| `player_tick` | `player_mover`, `zero_small_speeds` | `move_predict` |

The cut between `entity_tick` and `player_tick` has the highest cost: 10 functions and 3 types.
RFD 26 names this cut, and two production crates are its witnesses. The fields `colliders`,
`step_colliders`, `lines` and `candidates` of `Scratch` stay private. No type property moves to a
user crate. No free function replaces a method.

`entity_tick` has two functions with the name `offset_block` in its tree: the public one of
`support.rs` and the private one of `move_body.rs`. The pull request of `entity_tick` gives the
second one a name of its own.

### The standard library

`AGENTS.md` says that a new library crate starts as `#![no_std]` unless a dependency forbids it.
This RFD reads "forbids" so: a dependency forbids it when that dependency links `std`. The crate
then does not build for a target without `std`, so the attribute gives the user nothing.

| Crate | Start | Reason |
|---|---|---|
| `collision_shape` | `#![no_std]` with `alloc` | `glam` with `nostd-libm`, `bitflags`, `mcrs_voxel` and `libm` build without `std`. |
| `collision_world` | `std` | `rustc-hash`: its `FxHashMap` is an alias of the `HashMap` of `std`, behind its feature `std`. `BlockOverlay` holds one in a public field, and `move_predict` passes one. `alloc` has no hash map. |
| `collision_query` | `std` | `collision_world`, for the map of `BlockOverlay`. |
| `motion_state` | `#![no_std]` with `alloc` | `collision_shape`, `glam` with `nostd-libm`, `mcrs_voxel` and `pose` build without `std`. |
| `player_motion_state` | `std` | `trig`: its sine table uses `LazyLock` and `f64::sin` of `std`. Also `collision_world`. |
| `entity_tick` | `std` | `trig`, and `collision_world`. |
| `body_grid` | `std` | `entity_tick`, thus `trig`. `BodyGrid` also holds an `FxHashMap`. |
| `player_tick` | `std` | `trig`, and `entity_tick`. |

**Superseded in part**: `motion_state` uses `std`, because it holds `Rotation`, the limited
form of `Look`, and the crate of `Look` needs `std`. Only `collision_shape` is `no_std`.

The two `no_std` crates change little code. `collision_table_builder.rs` interns the shapes in a
`HashMap` of `std`. It only reads and writes single keys, so a `BTreeMap` of `alloc` gives the
same result. `grid_lines.rs` calls `f64::round` of `std` once, and `libm::round` replaces it.
`motion_state` calls no float method and holds no collection.

`libm` gives the same bits as `std` for `sqrt`, `floor`, `ceil` and `round`. `sqrt` is correctly
rounded in both, and the other three are exact. `libm` is a dependency of the workspace already.
The arithmetic that `libm` can change is in the `std` crates: `acos` in `move_body.rs`, and the
sine table of `trig`. The parity fixtures of the player in `player_tick` check the bits after
each step.

### The tests and the benches

Each module of `tests/it` moves to the crate of the items that it tests. No case is deleted.

| Module | Moves to |
|---|---|
| `kernel` | `collision_query` |
| `sight_ray` | `collision_world` |
| `invariants`, `entity` | `entity_tick` |
| `push`, `boundaries` | `body_grid` |
| `player`, `recorded_player`, `select_pose`, and `tests/fixtures/player` | `player_tick` |
| the cases of `server_part` in `player` | `move_predict` |
| `benches/kernel.rs` | `player_tick`, with `body_grid` as a dev-dependency |

### What a user gets

- A crate that needs a box takes `collision_shape` and four dependencies, and builds without
  `std`.
- A host that builds the collision table takes two crates and no tick.
- A path search takes the queries and no state of an entity.
- A server crate that stores the state of a player takes no tick.
- A client takes the player tick without the body grid and the push.
- A foreign host for the movement checks links the crates that `move_predict` names, and
  implements `CollisionWorld` and `BodyView` as before.

### The texts that change

The author searched each file that is not a Rust file for the name `mcrs_minecraft_physics`.

- `AGENTS.md`: the example of `BodyView` and `NoBodies` names the crate `collision_query`.
- `.agents/rules/simulation.md`: the path of `physics` becomes the paths of the new crates.
- `docs/crates.md`: the eight crates and the fixtures crate replace the line of `physics`.
- `docs/physics-architecture.md`, section 8.7 and two more lines: the table of crates. Section 9:
  the line of `server_part` names `move_predict`.
- `docs/damage.md`, `docs/pose.md`, `docs/spec/attributes.md`, `docs/spec/movement-checks.md`,
  `docs/spec/pathfinding.md`: each names the crate of one item.
- `docs-site`: `concepts/world-and-entities.mdx`, `crates/overview.mdx` in English and in
  Russian, and `reference/glossary.mdx`.
- `tools/mcrs_minecraft_client_recorder/README.md` and `record.sh`: the path of the recorded
  fixtures and the name of the test crate.
- `xtask/src/checks.rs`: the list of crate names holds `mcrs_minecraft_physics`.
- The root `Cargo.toml`: the workspace dependencies.
- `.deslop-please.allow`: the line of `physics` goes in step 8 of the migration.

The published RFDs 5 and 23 name the crate as a fact of their date. They do not change.

## Migration

Each step is one pull request of the type `refactor`. No step changes behaviour. Each step moves
the lowest part out of `physics`. `physics` then depends on the new crate, and each user changes
its `use` lines in the same pull request. No step leaves a re-export of a moved item.

1. **Placement.** Move the four types and the two procedures of section "Placement" into their
   files.
2. **The fixtures crate.** Add `physics_fixtures` in `tools/`. Move the four gated modules and
   `ListedBodies`. Remove the feature `testing` of `physics`.
3. **`collision_shape`.** Add the directory `crates/rules/physics/`. Move its 14 files. Start the
   crate as `#![no_std]`. Replace the `HashMap` of `collision_table_builder.rs` with a
   `BTreeMap`, and `f64::round` with `libm::round`.
4. **`collision_world`.** Move its 8 files.
5. **`collision_query`.** Move its 11 files.
6. **`motion_state`.** Move its 9 files. Start the crate as `#![no_std]`.
7. **`player_motion_state`.** Move its 3 files.
8. **`entity_tick`.** Move its 14 files. `physics` then has 10 entries. Remove its line from
   `.deslop-please.allow`.
9. **`body_grid`.** Move its 5 files and the feature `bevy`.
10. **`player_tick`.** Move its 3 files to `crates/rules/physics/mcrs_minecraft_player_tick`.
    Move `server_part.rs` into `move_predict`, and its cases into `tests/it` of `move_predict`.
    Delete the crate `mcrs_minecraft_physics` and its path. Change the texts of section "The
    texts that change". Run the lint on `move_predict`, which then has 12 entries.

The checks of each step:

- `cargo nextest run -p <crate>` for each crate that the step touches;
- `deslop-please --lang rust --allow .deslop-please.allow` reports no new finding;
- the command of section "The witness for each pair" for each pair that the step makes;
- `ls <crate>/src | wc -l` gives at most 15 for each new crate.

`crates/rules` goes from 7 to 8 directories. `crates/rules/physics` ends with 8 crates.
`crates/rules/entity` goes from 8 to 7 crates. `tools/` gets one crate.

## Options not chosen

- **Five crates, as RFD 26 estimates.** Five crates can hold the 67 files by the count. But no
  set of five parts has a witness for each pair and passes `shallow-module`. The options below
  give the merges that the author checked.
- **The shapes apart from the block tables.** `collider.rs` makes seven private items of the
  shapes public. The lint reports the shapes crate: 24 shown, 19 hidden, and `Aabb` shows 13
  functions.
- **One crate for the world aspect and the queries.** It has 20 files.
- **One state crate with `EntityState`, `Rest` and `MovePath`.** The lint reports it: 13 shown,
  4 hidden, 9 things. Without these three files the crate shows 7 things.
- **The state of the player in `motion_state`.** The lint reports it: 15 shown, 4 hidden,
  11 things.
- **The state types in `entity_tick`.** The crate then has 23 files.
- **The move procedure apart from the entity tick.** No production crate names `move_body`
  without `tick_entity`. The pair has no witness.
- **The grid rows and `BodyView` in `body_grid`.** `collision_query` then depends on
  `body_grid` for `BodyView`, and `push.rs` of `body_grid` reads `Scratch` of `collision_query`.
  The two crates then depend on each other.
- **`server_part.rs` in `player_tick`.** `player_tick` then depends on `body_grid`. The pair
  `entity_tick`, `body_grid` has no witness.
- **`server_part.rs` in `body_grid`.** `body_grid` then depends on `player_tick`. The pairs
  `entity_tick`, `player_tick` and `motion_state`, `player_motion_state` have no witness.
- **A ninth crate for `server_part.rs`.** It is a crate of one file with no user. Determination 7
  of RFD 26 refused such a crate, and determination 24 of RFD 14 does not allow it.
- **`server_part.rs` in `move_validate`.** `move_validate` is in layer 3 and reads no world.
- **Wire the server part into the server first.** A wiring adds behaviour, and each step of this
  RFD is a `refactor` step that changes no behaviour.
- **"A type moves only down" against `move_predict`.** RFD 26 refuses the move of a property of
  a type into the crate of its user. `server_part` is not a property of a type of the kernel.
  It is the procedure of the server copy, and `ServerCopy` moves with it to the crate that owns
  that concept. That is the move the rule asks for.
- **`edge_back_off.rs` in `collision_query` and `push_out.rs` in `player_tick`.** Determination
  22 of RFD 14 puts each procedure in its one calling file. In `collision_query`, the cut also
  made `back_off` and `Edge` with 5 fields public.
- **`std` for each of the eight crates.** `collision_shape` and `motion_state` have no dependency
  that links `std`. (Superseded for `motion_state`: the crate of `Look` needs `std`.)
- **Move the presets of `MotionRow` to their user crates.** RFD 26 refuses the move of a property
  of a type into the crate of its user. The move only lowers a count.
- **The eight crates in `crates/rules/entity`.** The directory then holds 7 + 8 = 15 crates and
  has no margin.
- **One box type with `mcrs_minecraft_voxel_shape`.** That crate has a box of `f32` for face
  occlusion. The kernel has a box of `f64` for collision. A merge is a new design, not a cut.
- **A feature in place of a crate, a module directory, a merge of two files, a unit struct as a
  name space.** RFD 26 refuses each of them.

## Open questions

None.

## What would reopen this

- A new file in `collision_shape` or in `entity_tick`. Each has 15 entries, so it has no margin.
- One more shown thing in `motion_state`. It shows 7 things, and the limit of the lint is 7.
- A dependency from `item_entity` to an upper part. The pair `collision_shape`,
  `collision_world` then has no witness.
- A dependency from `client_world` to `body_grid` or to `move_predict`. The pair `entity_tick`,
  `body_grid` then has no witness.
- A user of `pathfind` that also holds `entity_tick`. This changes nothing: `pathfind` itself
  stays the witness. A dependency from `pathfind` to `entity_tick` removes it.
- A result of the installed lint on a new crate that differs from the table of section "The
  crates".
- A dependency from `engine_entity_motion` to `move_predict`. Three pairs then lose their
  witness. Section 8.6 of `docs/physics-architecture.md` puts the planned caller of the server
  part after the main pass, so the wiring must not go through `engine_entity_motion`.
- A `trig` without `std`, or a map of `BlockOverlay` without `std`. Then the crates above them
  can start as `#![no_std]`.

## Objections

The review pass of RFD 1 did not run. No objection is recorded. A second agent that did not
write this RFD reads it. Its objections go here.

## References

- RFD 1: Requests for Discussion. `docs/rfd/0001-requests-for-discussion.md`.
- RFD 14: The crate rule and the sub-group directories of a layer.
  `docs/rfd/0014-crate-rule-and-layer-groups.md`.
- RFD 17: The first batch of strict crate cuts. `docs/rfd/0017-strict-cuts-batch-one.md`.
- RFD 23: The interfaces of the core, numeric and voxel crates.
  `docs/rfd/0023-core-numeric-voxel-interfaces.md`.
- RFD 26: The cut criteria for a crate that has no witness.
  `docs/rfd/0026-crate-cut-criteria.md`.
- `AGENTS.md`, sections "Layers" and "Ownership, locks, dispatch and allocation".
- `docs/physics-architecture.md`, sections 8.6 and 8.7.
- `docs/spec/entity-physics.md`.
- `docs/spec/movement-checks.md`, MVC-VAN-008 and MVC-VAN-009, and the table of layers.

## Status

2026-12-07: first text. The author measured the facts at commit `155b6557f`. No determination
exists. Four questions are open.

2026-12-07, determination: the coordinator gave the rules for the four open questions and the
place of `motion_state` for the maintainer. Determinations 1 to 5 record the rulings. The author measured
the new rows of section "The crates" at commit `525c179d9`. In that scratch tree, `entity_tick`
showed 16 entries, because `tick_outcome.rs` and `edge_back_off.rs` stayed separate files. After
the placement of step 1 the crate has 15 entries. The lint result of `move_predict` with 12
entries is a check of step 10, not a measurement. The state is published. Step 1 can start.
