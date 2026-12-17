# RFD 58: The entity physics pass

- Authors: andreypfau
- State: discussion
- Labels: engine, physics, simulation

This RFD gives the shape of the entity physics pass of a dimension world. The pass moves every
server-simulated entity in one tick: collision, gravity and the push between entities. Read this
RFD before you change the pass, the body grid, the components of an entity that moves, or a write
from one entity to another.

The maintainer made the determinations in section "Maintainer determination". The author filled
in the rest. The text marks each detail of the author as a proposal.

## Terms

- **Pass**: the one parallel system that steps each server-simulated entity once in a tick.
- **Body**: an entity that the pass steps or that the pass reads as a neighbour. Mobs, items,
  falling blocks and players are bodies.
- **Body grid**: the spatial index of bodies that the pass reads for the push.
- **Rebuild**: the computation of the whole body grid from the components of the bodies.
- **Outbox**: the per-thread lists that the pass appends to.
- **Write queue**: the one queue of writes to entities: hits and impulses.
- **Apply step**: the one serial system that applies the write queue.

## Problem

1. **One component has many writers.** `MotionState` holds the whole old entity row: key, body,
   the living part, age, rest and the last path. The pass, `apply_entity_writes`, `project_motion`
   and the client receive write it. The grid owner cannot tell a write of the pass from another
   write by change detection. So the pass stamps a tick by hand (`Regrids.stepped`) and pairs
   `bypass_change_detection` with `set_changed`.
2. **The grid has an incremental owner.** `own_body_grid` keeps `BodyGrid` up to date with
   `GridSlot`, `TileEdits`, `SlotChange`, `PartWork`, `TileWork`, `Regrids`, the observer
   `leave_grid` and three `RemovedComponents` readers. It still visits every `GridSlot` in each
   tick. So the upkeep is not proportional to change, and a rebuild costs the same order.
3. **Copies exist only to feed the kernel.** `project_motion` copies ten attribute values into
   `Living.attributes`. `MobIntent` carries the choice of the AI into the pass, which merges it
   into `Living`. Both exist because the kernel takes `&mut EntityState`.
4. **Two step paths.** `drift` steps an entity outside the grid with no AI and no living part.
   `step` with `simulate` steps the rest. Each path repeats the wake, the age, the expiry and the
   test "moved". The tests already differ.
5. **Three write queues.** `PendingHits` with two `ApplyOrder` modes, `EntityWrites` with
   `MobIndex`, and the per-thread lists `CrowdCandidates` and `Expired` carry writes to entities.
   `apply_entity_writes` runs twice in a tick.
6. **Players are not bodies on the server.** No system writes a player row to `BodyGrid`, so mobs
   and players do not push each other on the server.
7. **The design document describes much that is not built.** `docs/physics-architecture.md`
   describes collider and explosion groups, dependency counters, an exact-parity mode and a player
   row table. No crate has `PositionRow`, `PlayerRows`, `ColliderGroup`, `ExplosionGroup` or
   `TickListSeq`. The cells that it describes exist, but a separate change cuts them.

## What is known

Each statement is a read of the code at `origin/main`, commit `d522153dc5`, unless the row says
otherwise.

| Fact | Value | Command |
|---|---|---|
| Writers of `MotionState` on the server | the pass, `apply_entity_writes`, `project_motion`; spawners insert it (`spawn_mob_entities`, `begin_falls`, `spawn_motions`) | `grep -rl MotionState crates --include='*.rs'` |
| The owner visits every slot | `slots.par_iter_mut()` in `own_body_grid` | `sed -n 90,96p crates/engine/entity/mcrs_minecraft_engine_entity_motion/src/body_grid_owner.rs` |
| A rebuild is the test oracle | `the_grid_that_the_pass_keeps_equals_a_rebuild` | `grep -n rebuild crates/engine/entity/mcrs_minecraft_engine_physics/tests/it/pass.rs` |
| Files that the migration deletes whole | 724 lines in 13 files: `body_grid_owner.rs`, `tile_edits.rs`, `regrids.rs`, `crowd_candidates.rs`, `expired.rs`, `grid_slot.rs`, `mob_intent.rs`, `motion_state.rs`, `entity_writes.rs`, `mob_index.rs`, `project_motion.rs`, `collider_ends.rs`, `entity_state.rs` | `wc -l` of these files |
| Unbuilt names of the document | no file in `crates/` has them | `git grep -l -e PositionRow -e PlayerRows -e ColliderGroup -e ExplosionGroup -e TickListSeq -- crates` |
| `ColliderEnds` | used only by a test; `BodyGrid::colliders` returns nothing | `grep -rn ColliderEnds crates` |
| The kernel writes the living part | input, speed and jump delay from `Steering`; never `Orientation` | `grep -n living crates/rules/physics/mcrs_minecraft_entity_tick/src/tick_entity.rs` |
| The pass reads blocks in place | `BlockWorld` over `WorldView`; the kernel appends block writes to `BlockAction`, and the pass clears the list after each step: nothing applies or reads them | `grep -n 'actions.clear' crates/engine/entity/mcrs_minecraft_engine_entity_motion/src/motion_step.rs` |
| Block writes are deferred | `place_blocks`, `begin_falls`, `break_blocks` and `/fill` write `BlockSetRequest`; `run_block_simulation` applies it in `WorldWrite` | `grep -rn BlockSetRequest crates --include='*.rs'` |
| Readers of `StepOutcome` | `decide_falls` and `step_items` read the start position of each body that the pass stepped in this tick; the damage apply reads it for a dead body; replication reads the kernel result. Each tests `is_of(tick)`; the pass writes the component with `set_if_neq` | `grep -rn 'is_of(' crates --include='*.rs'` |
| Hits are a plugin point | `PendingHits` with the sets `DamageSet::PacketFilter` and `DamageSet::Filter`, where a system can remove a hit | `crates/engine/entity/mcrs_minecraft_engine_damage/src/damage_set.rs` |
| Cells exist | `mcrs_minecraft_engine_cells`; `CellEntityIds` in `EntityPhysicsPlugin`; `BlockWorld` maps `Unavailable::Foreign` to unloaded | `ls crates/engine/host` |
| `BlockWorld::section` computes `SectionMasks` from the palette at each lookup | the cause of `SectionCache` | `sed -n 25,45p crates/rules/entity/mcrs_minecraft_collision_table/src/block_world.rs` |
| Baseline tick, current design | 3.64 ms (3.58 to 3.70) for 50,000 walkers, half of them with a `Steering`, and 50,000 items; 16 threads, Apple M4 Max | `CARGO_BUILD_RUSTC_WORKSPACE_WRAPPER= cargo bench -p mcrs_minecraft_engine_physics --bench entity_pass -- --warm-up-time 2 --measurement-time 10` |

No measurement of the grid upkeep alone exists. No measurement of 100,000 mobs exists.

The pull request of branch `refactor/mob-ai-same-tick` brings AIT-LAG-013 to
`docs/spec/entity-ai-timing.md`. It is not on `main` yet. The rule says: a decision of the AI reads
the blocks that the physics of the same mob reads. A block write of the tick is visible from the
next tick. On that branch the AI runs after `TickSet::ClientInput` and before `TickSet::Simulate`,
reads blocks through `WorldView`, and still writes `MobIntent`.

## Maintainer determination

These are the maintainer's.

1. Physics runs as one parallel pass. It serves 100,000 mobs in one dimension world.
2. The body grid is rebuilt after each pass. Nothing keeps it up to date incrementally.
3. `MotionState` is split by writer. Each system writes only its own components.
4. One step path serves every kind of body.
5. A write to another entity goes through one write queue. One serial system applies the queue
   after the pass, in sorted order.
6. Players are in the body grid like other bodies.
7. A bench at 100,000 mobs proves the budget.
8. Logic without Bevy is a function over borrowed data: references, slices, iterators and small
   read traits. A Bevy query item passes straight in. No table, roster or snapshot copies ECS data
   so that a kernel can avoid a query.
9. An optimization does not make the code or the mental model more complex.
10. A dimension is one world. There are no cells, halos or shards in it. What crosses worlds goes
    through `DimInput` and `DimOutput`.

## Proposal

### State

Each value has one class from the skill `bevy-ecs`. This table is a proposal of the author.

| Value | Class | Owner | Cost |
|---|---|---|---|
| `Body`, `Gait`, `Age`, `NoGravity`, `Orientation`, `Steering` | authoritative | see "Components and writers" | none |
| attribute values of a mob | authoritative, in `MobAttributes` | the attribute systems | the kernel borrows them; no copy |
| the grid row of a body, the living flags | derived, not stored | computed by the rebuild from the components | `O(1)` per body |
| `BodyGrid` | materialized derived state of the bodies; a `GridRow` copies position, previous position, size and key, because the neighbours write their `Body` in parallel during the pass, so a query cannot read them | the rebuild system | see "Cost of the rebuild" |
| `Rest`: the skip of a fixed point (PHY-SKIP-001) | materialized derived state | the pass | one `Body` per entity; it pays back when a body is at rest |
| `StepOutcome`: start, end and kernel result of the last step | temporal fact of the last step | the pass | two vectors and three flags per entity |
| crowd hit, removal | temporal facts of one tick | the pass appends to the outbox | capacity is kept between ticks |
| hit, impulse | writes to an entity | the write queue | capacity is kept between ticks |
| `Movers` | materialized work queue for replication | the pass | unchanged |

`StepOutcome` stays a component, because its readers read it for each stepped body in each tick.
On the server they are `decide_falls`, `step_items`, `apply_hits` and `publish_motion`.
A message would carry one entry for each body. It holds the `MovePath` of the step. Its tick stamp
`stepped_at` stays, and the pass is its only writer. Change detection cannot tell "stepped in this
tick": the pass writes the component with `set_if_neq`, and the damage apply runs only when hits
are pending, so it does not run in each tick.

### Tick phases

The phases are those of `TickSet`. The sync points are the ends of the phases.

1. **`DomainInput`**: spawns, commands, block-place wake (`StirredTiles`). A command writes the
   own components of its target at once, for example `Body` for a teleport.
2. **`ClientInput`**: the accepted moves of the players, then the hits of the attack packets.
   They go into the write queue, and the apply step applies them in the order of the packets
   (ATK-ORD-002). This apply point stays outside `GameTickSystems`: a packet hit applies also when
   the tick command freezes the tick.
3. **AI**, after `ClientInput` and before `Simulate`: each mob writes its own `Steering` and
   `Orientation`. It reads blocks in place, as the pass does.
4. **`Simulate`, rebuild**: one system computes `BodyGrid` from every body, players included.
5. **`Simulate`, pass**: `par_iter_mut` over the bodies. Each entity reads the grid and the
   blocks, writes only its own components, and appends to the outbox.
6. **`Simulate`, drain**: one system appends the outbox to the write queue, and despawns the
   removed entities in one batched structural change. It does not sort.
7. **`WorldWrite`, block phases**: `BlockSimulationSet`, as today. It runs before the apply step.
   No rule of the specifications needs another order (PHY-BLK-001 only puts block writes after the
   pass).
8. **`WorldWrite`, apply step**: the sets `DamageSet::Collect` to `DamageSet::Apply`. The apply
   step sorts its part of the queue, then applies it.
9. **`WorldWrite`, merge point**: the grants of the AI proposals (AIT-CPL-002) and the claim
   arbitration (PHY-CMP-017). Grants and claims are not entries of the write queue. This RFD
   does not build them.
10. **`Project` and `Output`**: replication, as RFD 57 states.

The maintainer said "rebuilt after each pass". The author reads it as one rebuild between two
passes, and places the rebuild at the start of `Simulate`: after the pass of the previous tick and
after the inputs of this tick. Three reasons make this place necessary:

- PHY-CMP-021: the pass reads a player after the moves that the server accepted in this tick.
- A spawn or a teleport of this tick is in the grid of this tick.
- The apply step reads the grid that the pass read, as DMG-CRW-002 needs.

The pass reads the block storage in place, and no copy is made. A block write of the tick is a
`BlockSetRequest`, and `run_block_simulation` applies it in `WorldWrite`. So from `DomainInput` to
the end of `Simulate`, the storage holds the blocks at the end of the previous tick. That is the
state that PHY-CMP-009 names. The AI and the pass read the same blocks, as AIT-LAG-013 asks.

### Components and writers

This table is a proposal of the author. The types without "new" exist today. A `bevy` feature of
the rules crate derives `Component` on its type, as AGENTS.md permits. No wrapper type exists.

| Component | Crate (layer) | Holds | Writers, by phase |
|---|---|---|---|
| `MotionKind` | `engine_entity_motion_state` (5) | the type data, set at spawn | spawn |
| `EntityUuid` | `entity_key` (4) | the order key (PHY-CMP-013) | spawn |
| `Body` | `motion_state` (4) | position, velocity, flags, support, fall distance, stuck | input: spawn, command, the packet apply point (knockback before the AI). `Simulate`: the pass. `WorldWrite`: the apply step |
| `Gait` (new) | `motion_state` (4) | input, speed, jump, jump delay, travel, powder snow flags | the pass |
| `Steering` | `motion_state` (4) | the move that the AI chose | the AI, only on a change |
| `Orientation` | `motion_state` (4) | yaw, pitch, head yaw, body yaw | the AI on the server; packets on the client |
| `Age` (new) | `entity_tick` (4) | age and item phase | the pass; spawn sets the phase |
| `NoGravity` (new) | `motion_state` (4) | the flag | spawn, command |
| `StepOutcome` | `engine_entity_motion_state` (5) | start, end and kernel result of the last step | the pass |
| `Rest` | `entity_tick` (4) | awake, candidate or at rest, with a body | the pass |
| `Vitals` | `damage` (4) | health and death time | `tick_vitals`, the apply step |

"One writer" means one writer in each phase. `Body` has writers in the input phases, the packet
apply point, the pass in `Simulate`, and the apply step in `WorldWrite`. This reading is the
author's.

The pass wakes a body at rest when `Body`, `Steering`, `Orientation`, `Vitals`, `NoGravity` or the
attributes changed since its last run, when its death time counts, when a push or the crowd rule moves it
before the kernel runs, or when a section of its read zone loads or unloads (PHY-SKIP-002). Bevy
change detection gives the first fact without a stamp: a system does not see its own writes of
its previous run as changes. Thus only the pass writes `Rest`. The stamp `Regrids.stepped` and
the pairs of `bypass_change_detection` and `set_changed` on `MotionState` go. The write of
`StepOutcome::stepped_at` through `bypass_change_detection` stays. The AI
writes `Steering` only when the value changes; otherwise no mob comes to rest.

On the client the same components hold the same facts. The client writes `Body` and `Orientation`
from packets, as AGENTS.md asks for a fact that both sides hold.

A player is a body with its own components: `Transform` and the player state. The pass does not
step a player. The rebuild reads the player components and writes a player row. The server does
not push a player: the pass queues a push only for a mob, and a player row exists so that the
player pushes mobs. One position component for every entity is its own change, step 6 of the
migration.

### Kernel outline

The outline is a proposal of the author. Names can change in review.

```rust
pub struct Moving<'a> {
    pub key: EntityUuid,
    pub kind: &'a MotionRow,
    pub body: &'a mut Body,
    pub age: &'a mut Age,
    pub rest: &'a mut Rest,
    pub no_gravity: bool,
    pub living: Option<LivingMoving<'a>>,
}

pub struct LivingMoving<'a> {
    pub gait: &'a mut Gait,
    pub steering: Option<&'a Steering>,
    pub orientation: &'a Orientation,
    pub attributes: Option<(&'a AttributeSet, AttributeBases)>,
    pub alive: bool,
}

pub fn tick_entity<W: CollisionWorld, B: BodyView>(
    view: View<'_, W, B>,
    side: Side,
    moving: Moving<'_>,
    wake: Wake,
    actions: &mut Vec<BlockAction>,
    scratch: &mut Scratch,
) -> TickOutcome;

pub fn push_entity<B: BodyView>(
    bodies: &B,
    of: &GridRow,
    rules: &PushRules,
    stream: &KeyedStream,
    velocity: &mut DVec3,
    scratch: &mut Scratch,
) -> PushOutcome;
```

- `Moving` holds borrows of one query item. It copies no component.
- `LivingMoving::attributes` replaces `MotionAttributes` and `project_motion`. The pass borrows the
  `AttributeSet` of `MobAttributes` and the bases of the entity type. `None` gives the default
  values. A trait has one production implementation here, and an empty host is not a reason for a
  trait (AGENTS.md).
- `BodyView`, `CollisionWorld` and `push_entity` stay as they are. The pass gives `BodyGrid` to
  every body. A body outside the grid, such as an item, has no own row and gets no push.
- `EntityState`, `Living` and `MotionAttributes` go.

### The write queue

This section is a proposal of the author.

The write queue is the one queue of writes to entities. `PendingHits` becomes it; its name can
change in review. An entry is a hit or an impulse:

```rust
pub struct EntityWriteEntry {
    pub target: Entity,
    pub target_key: EntityUuid,
    pub writer_key: WriterKey,
    pub sequence: u32,
    pub write: EntityWriteKind,
}

pub enum EntityWriteKind {
    Hit { hit: Hit, crowd: Option<CrowdCount>, knockback: Option<Knockback> },
    Impulse(DVec3),
}
```

One apply function serves both apply points, and it has no order mode. It applies the entries in
the order of the queue. A sort system in `WorldWrite` replaces `ApplyOrder`:

1. The packet systems append in the order of the packets. The apply step runs once after them,
   before the AI and the pass (ATK-ORD-002, AIT-RFX-006). It does not sort.
2. The drain and the writers in `DamageSet::Collect` append. The apply step in `WorldWrite`
   sorts this part by `(target_key, writer_key, sequence)` first (PHY-CMP-015). The
   write tick is the same for each entry, so it is not a part of the key.

The sets `DamageSet::PacketFilter` and `DamageSet::Filter` stay. A plugin removes an entry there,
before each apply. This is the plugin point that AGENTS.md asks for.

For each entry the apply step does this:

- A hit applies through the one damage function of `mcrs_minecraft_engine_damage`. A crowd hit
  first subtracts the bodies that died earlier in the same crowd (DMG-CRW-002). The row of a dead
  body comes from `BodyGrid` at the start position of its `StepOutcome`. The grid is still the one
  that the pass read. A player has no `StepOutcome`, because the pass does not step it. Nothing
  moves a player between the rebuild and the apply step, so the row of a dead player comes from
  `BodyGrid` at the current position of the player.
- The knockback of a hit is computed when the hit applies, from the result of the hit. A
  rejected hit gives no knockback, a `NO_KNOCKBACK` damage type removes the direction, and a
  knockback builds on the earlier knockbacks of the same batch. So a knockback is a field of the
  hit entry, not an impulse that is queued before the hit applies. `Knockback` is a value type of
  `mcrs_minecraft_engine_damage`: the strength and the yaw of the attack, and the position of the
  attacker. The default knockback moves the target away from that position (DMG-KB-001 step 2).
  The extra knockback uses the strength and the yaw (ATK-KB-002). The vanilla attack crate fills it.
- An impulse adds to `Body.velocity` of the target.

So `ApplyOrder`, `EntityWrites`, `EntityWrite` and `apply_entity_writes` go.

The outbox is one `Parallel<Vec<PassEntry>>`. A `PassEntry` is a crowd hit, an own hit of
DMG-ORD-002 (step, inside, fall, freezing), or a removal. It replaces `CrowdCandidates` and
`Expired`. Today the kernel records the step, inside and fall actions as `BlockAction`, and the
pass drops them, so only the crowd hit applies. The new variant carries these hits.

Today no entry of the pass targets another entity: a crowd hit targets its own writer. A row names
its entity through its key: the drain or the apply step looks up the `Entity` in `MobIndex`. Thus
`BodyGrid` has no type parameter.

### Cost of the rebuild

Let `n` be the count of bodies and `t` the count of occupied tiles of 32 by 32 blocks.

1. The rebuild visits each body in parallel and appends one `GridRow` to a per-thread list: `O(n)`.
   A row is under 100 bytes, so 100,000 rows write under 10 MB.
2. It sorts the rows by tile and key: `O(n log n)`.
3. It writes the bucket index of each occupied tile: `O(t × 1025)`, as `TileBodies::fill` does
   today with buckets of one block.
4. It sets the reach to the largest half width of this tick. Today the reach only grows.

The rows, the index and the map keep their capacity between ticks. `BodyGrid::swap` inserts a tile
with `entry().or_default()`, so a new occupied tile allocates. The proposal of the author: the
rebuild keeps a tile that becomes empty, and removes it after 600 ticks (30 seconds) with no body.
Memory is then bounded by the tiles of the last 30 seconds. A steady tick allocates nothing. The
pass already visits every body, so the rebuild does not change the order of the tick cost. The
upkeep of today also visits every slot. The bench decides whether step 3 needs a coarser bucket.
That change is a constant, not a new mechanism.

### Bench and pass criteria

The bench extends `TestScene` of `mcrs_minecraft_engine_physics_fixtures` and the benches of
`mcrs_minecraft_engine_physics`. The scenes and the numbers are proposals of the author.

- **Spread**: 100,000 mobs on a flat floor, half of them with a `Steering`, and 100 player rows.
- **Pens**: 100,000 mobs in pens of 30 on 2 by 2 blocks. The crowd rule is active.
- **Rebuild alone**: the rebuild of 100,000 rows, as a separate bench function.
- **Upkeep alone**: `own_body_grid` of today on the spread scene. It is the baseline of criterion 2.

Each mob has a real `MobAttributes` with modifiers, so the bench pays the cost of the attribute
read. Today
`TestScene` builds `Living::of` with default values. The measured tick is the rebuild, the pass,
the drain and the apply step. It excludes the AI, which has its own bench. The reference machine
is the machine of the baseline row: Apple M4 Max. Each run reports 8 and 16 threads.

The criteria:

1. The median tick of each scene is at most 10 ms on 8 threads. A tick is 50 ms. The maintainer
   set this budget (resolved question 8).
2. On the spread scene, the rebuild costs no more than the upkeep that it replaces. The baseline
   is the bench "Upkeep alone" of step 1 of the migration.
3. A test with a counting allocator shows zero allocations in a steady tick of 10,000 mobs. A
   steady tick has the same set of occupied tiles as the tick before it.
4. After 200 ticks, the state of each scene is the same bit for bit on 1 thread and on 8 threads
   (RFD 2: the result does not depend on the count of threads).

### Crates

This RFD adds no crate. The layers are those of AGENTS.md.

| Crate | Layer | Change |
|---|---|---|
| `mcrs_minecraft_motion_state` | 4 rules | `Gait`, `NoGravity`; `bevy` derives; `Living` and `MotionAttributes` go |
| `mcrs_minecraft_entity_tick` | 4 rules | `Moving`, `Age`; the new `tick_entity`; `EntityState` goes |
| `mcrs_minecraft_body_grid` | 4 rules | the rebuild function; `ColliderEnds` goes |
| `mcrs_minecraft_engine_entity_motion_state` | 5 engine | `MotionState`, `MobIntent`, `GridSlot` go |
| `mcrs_minecraft_engine_entity_motion` | 5 engine | the rebuild system, the pass, the outbox, the drain; the upkeep goes |
| `mcrs_minecraft_engine_physics` | 5 engine | the plugins, the bench |
| `mcrs_minecraft_engine_damage` | 5 engine | the write queue and the apply step; `ApplyOrder` goes |
| `mcrs_minecraft_engine_mob` | 5 engine | `EntityWrites` goes; `MobIndex` stays |
| `mcrs_minecraft_engine_mob_ai` | 5 engine | writes `Steering` and `Orientation` |
| `mcrs_minecraft_engine_mob_attributes` | 5 engine | `project_motion` goes |
| `mcrs_minecraft_engine_entity_motion_replication` | 5 engine | reads the split components |
| `mcrs_minecraft_client_entity` | 5 engine | writes the split components from packets |
| `mcrs_minecraft_vanilla_falling_block`, `_item_entity`, `_player_attack`, `_command_set` | 6 vanilla | read the split components; knockback is a field of the hit entry |

## Migration

The migration starts after the cut of the cells merges. Each step is one commit that builds and
passes its tests. A step deletes the types it names.

1. **Baseline.** Add the four bench scenes, the allocation test and the thread-count test to
   today's code. Record the numbers in the pull request body. Deletes nothing.
2. **Rebuild the grid.** Add the rebuild system at the start of `Simulate`. Deletes
   `own_body_grid`, `GridOwner`, `PartWork`, `TileWork`, `TileEdits`, `TileBatch`, `Departure`,
   `Arrival`, `SlotChange`, `Regrids`, `stepped_since`, `leave_grid`, `GridSlot` and
   `ColliderEnds`. `movers_pending` and `step_effects_pending` test only their queues. The dead row
   of the damage apply comes from the grid. Today `GridSlot` selects `drift`. A body with no
   living part has no row, so after this step the pass selects `drift` when the body has no
   living part and no `MobIntent`. After step 3, the test is only the living part.
3. **Split `MotionState` by writer; the AI writes its own components.** This step comes after the
   same-tick AI change merges. Add the components of section "Components and writers" and the
   new `tick_entity`. Deletes `MotionState`, `EntityState`, `Living`, `MotionAttributes`,
   `project_motion`, `motion_field`, `MobIntent`, `apply_intent` and `steer`, with each
   `bypass_change_detection` and `set_changed` pair on `MotionState`. `StepOutcome::stepped_at`
   stays.
4. **One step path.** Deletes `Drifting` and `drift`.
5. **One write queue.** Add the outbox, the drain, the impulse entry and the knockback field of
   the hit entry. Deletes `CrowdCandidates`, `CrowdCandidate`, `Expired`, `Expiry`,
   `collect_step_effects`, `ApplyOrder`, `EntityWrites`, `EntityWrite` and `apply_entity_writes`.
   `MoverQueues`, `collect_movers` and `MobIndex` stay.
6. **One position component.** One position for every entity, players included, as its own
   change.
7. **Players in the grid.** The rebuild writes a row for each player. Deletes nothing. A test
   shows that a player pushes a mob on the server.
8. **The section cache and `Rest`.** Run the bench without `SectionCache`. If the criteria hold,
   delete `SectionCache` and `CachedSection`. Run the spread bench without `Rest`. Unless `Rest`
   gives a gain above the noise, delete it. If they do not hold, the result goes to the maintainer.
9. **The document.** Delete `docs/physics-architecture.md` and fix the 19 tracked files that link
   to it. Open one issue for each open item of its section 15 that is still open, and one issue
   for each of sections 7.4, 7.5 and 8, and one for the colliders of the follow-up work. Move this RFD to committed, and update the site page of the
   parallel tick.

Step 1 comes first, and step 9 comes last.

Follow-up work, not part of this RFD: the collision of boat, minecart and shulker colliders
against entities. These colliders do not collide with entities today. Step 9 opens a separate
issue for them.

### What this RFD replaces in `docs/physics-architecture.md`

| Section | Fate |
|---|---|
| 0 Decisions, 1 Load model | replaced by this RFD |
| 2 Policies | the rows of the pass are replaced by this RFD; the rows of claims, explosions, block work and raids go with 7.4 and 7.5 |
| 3.1 to 3.4, 3.7, 3.9 The hot loop | replaced by sections "Tick phases", "The write queue" and "Cost of the rebuild" |
| 3.5 Sequential groups, 3.8 Exact-parity mode, the dependency counters of 3.9 | dropped: no code exists |
| 3.6 Mount trees | dropped: no code exists; a mount RFD states it when mounts are built |
| 4 Keys | replaced by PHY-CMP-013 and section "The write queue"; the id ranges go with RFD 57 |
| 5 AI | replaced by `docs/spec/entity-ai-timing.md` after the same-tick AI change |
| 6 Data layout, 6.9 a kind from a plugin | replaced by sections "State" and "Components and writers" |
| 7.1 to 7.3 Partitioning | dropped with the cells |
| 7.4, 7.5 Block shards | not replaced here; step 9 files an issue |
| 8 Players and the movement checks | not replaced here; step 9 files an issue |
| 9 Kernel API | replaced by section "Kernel outline" |
| 10 Verification | replaced by section "Bench and pass criteria" |
| 15 Open questions | each open item becomes an issue in step 9 |

### Edits to the specifications

- PHY-CMP-018 loses its pre-pass of collider groups.
- PHY-CMP-019 and PHY-DEV-008 lose the push cap. The game has no such cap.
- PHY-ORD-010 and AIT-LAG-013 lose the exact-parity mode.
- PHY-CMP-015 loses the text about cells and late writes from another cell, and the write tick
  goes from its sort key: each write of the queue has the tick of the apply step.
- PHY-CMP-021 loses the text about the copy of each cell and the alternative that reads each
  player in each cell.

## Options not chosen

- **Keep the incremental upkeep.** It visits every slot in each tick, so it gives no gain in order
  over a rebuild, and it adds five concepts.
- **A sequential pass in key order.** It removes the staggered push of PHY-CMP-027 and the dead
  list of DMG-CRW-002. Determination 1 rejects it.
- **A table of rows that the kernel reads.** It was the old design. Determination 8 rejects it.
  `BodyGrid` is not such a table: it holds only the neighbour data of the push, which a query
  cannot read while the neighbours write their `Body` in parallel.
- **Messages from inside the pass.** A Bevy `MessageWriter` cannot be shared by `par_iter_mut`.
  The outbox is the plain form.
- **`StepOutcome` as a message.** Its readers need it for each stepped body in each tick, so a
  message would carry 100,000 entries in each tick.
- **Packet hits after the pass.** A hit from a packet then applies one tick of motion later than
  ATK-ORD-002 states.

## Risks

- The split adds query columns to the pass. More columns can cost cache misses. The bench of step
  3 shows it.
- A writer outside the pass that writes through `bypass_change_detection` does not wake a body at
  rest. A review rule covers it: a writer of `Body` outside the pass never bypasses change
  detection.
- The bucket index costs `O(t × 1025)`. A spread of few bodies over many tiles makes the index
  larger than the rows.

## Open questions

None.

## Resolved questions

1. **Place of the rebuild.** At the start of `Simulate`. Only there it meets PHY-CMP-021 and
   DMG-CRW-002.
2. **Exact-parity mode.** Dropped. No code exists, and it would be a second model of the order.
3. **Rows and entities.** A row names its entity through `MobIndex`; `BodyGrid` has no type
   parameter.
4. **Other parts of the old document.** No RFD is needed for sections 7.4, 7.5 and 8. Step 9 files
   them as issues.
5. **One position.** It is its own change, step 6, after the merged step 3.
6. **`Rest`.** Delete it, unless the spread bench shows a gain above the noise.
7. **Two apply points.** Accepted: one apply function at two places in the schedule, as
   ATK-ORD-002 requires.
8. **Budget.** 100,000 mobs run in 10 ms of the 50 ms tick on 8 threads, in the spread scene and
   in the pens scene. This is a pass criterion of the bench.
9. **Players and the push.** The server does not push a player. Only the own client of the player
   pushes it (PHY-CMP-012). The pass queues pushes only for mobs. A player row in the grid exists
   so that the player pushes mobs.
10. **Push cap.** Dropped from PHY-CMP-019 and PHY-DEV-008, because the game has no such cap. The
    edit is in the list of edits to the specifications.

## What would reopen this

- A bench where the rebuild costs more than the incremental upkeep and the tick misses the budget.
- A bench where the split components make the pass miss the budget at 100,000 mobs.
- A split of one dimension into shards. Then the seam is designed once, from the gameplay that
  exists at that time.

## Objections

The pass of a second agent ran. This text applies its verified findings. The maintainer answered
the open questions.

## References

- RFD 1: Requests for Discussion.
- RFD 2: Mission, principles and values.
- RFD 27: Cut the physics kernel into eight crates.
- RFD 57: Entity replication inside the dimension world.
- `docs/spec/entity-physics.md`, `docs/spec/entity-damage.md`, `docs/spec/entity-ai-timing.md`,
  `docs/spec/player-attack.md`.
