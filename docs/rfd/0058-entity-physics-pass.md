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
| Files that the migration deletes whole | 622 lines in 11 files: `body_grid_owner.rs`, `tile_edits.rs`, `regrids.rs`, `crowd_candidates.rs`, `expired.rs`, `grid_slot.rs`, `mob_intent.rs`, `motion_state.rs`, `project_motion.rs`, `collider_ends.rs`, `entity_state.rs`. `mob_index.rs` stays, and `entity_writes.rs` moves | `wc -l` of these files |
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

The rows below are a read of the code at `origin/main`, commit `a8989180b1`.

| Fact | Value | Command |
|---|---|---|
| Writers of `Defence` | `refresh_defence` and an observer on the add of a mob, both only for a mob, in `mcrs_minecraft_engine_mob_attributes`; the insert of a default value, in `mcrs_minecraft_engine_player_death` | `grep -rn Defence crates --include='*.rs'` |
| The max health | `max_health` of `mcrs_minecraft_engine_player_flow` reads the instances; `mob_vitals` reads only the base of the type | `grep -rn MaxHealth crates/engine --include='*.rs'` |
| The hit record holds the tick of the last hit | `LastHit::tick`; the AI keeps the record that its last step saw in its private component `AiMemory`, beside `MobAiState`, and reads the tick of the hit from it | `grep -n HitRecordState crates/engine/entity/mcrs_minecraft_engine_mob_ai/src/ai_memory.rs` |
| `MotionHold` on the server | the replication crate inserts it on a new body with no `MotionId`, and removes it when the body gets one | `grep -rn MotionHold crates --include='*.rs'` |
| `MotionHold` on the client | `hold_entities_that_do_not_step` inserts or removes it for each entity in each tick | the same command |
| Writers of `LocalMotion` | six files in three crates: `walk.rs`, `local_player_plugin.rs`, `block_breaking.rs`, `local_motion.rs`, `abilities.rs`, `dev_flight.rs` | `grep -rlE 'mut LocalMotion' crates --include='*.rs'` |
| Copies of the local player | `Sprint` copies `sprint0`; `Velocity` copies the velocity of the body in `LocalMotion` | `sed -n 70,85p crates/engine/client/mcrs_minecraft_client_local_player/src/walk.rs` |
| Uses of `Sprint` | `player_at.rs:19` inserts the first value; `walk`, `on_login` and `on_respawn` write it; `give_sprint_modifier` and `write_motion_inputs` read it with `Changed<Sprint>`; the camera reads it in two systems | `grep -rnw Sprint crates/engine/client crates/app/client --include='*.rs'` |
| The dependency of the attribute crate | `mcrs_minecraft_engine_mob_attributes` depends on `mcrs_minecraft_engine_mob`, which depends on `mcrs_minecraft_engine_damage` | `grep -n engine_ crates/engine/entity/mcrs_minecraft_engine_mob*/Cargo.toml` |
| The entity type of an entity | only `Mob::kind` on the server and `ClientEntity::kind` on the client hold it; `MotionRow` and the query of the damage apply have no type | `grep -n kind crates/engine/entity/mcrs_minecraft_engine_mob/src/mobs.rs crates/rules/physics/mcrs_minecraft_motion_state/src/motion_row.rs` |
| The `Age` of the client | the visual tick `tick_entities` is its one writer; four systems read `ticked`, which is "`Age` changed after my last run, and it is above 0" | `grep -rn 'ticked(' crates --include='*.rs'` |
| The preview of `/damage` | it reads `Option<&Defence>` and calls `preview` of the rules crate | `grep -n Defence crates/vanilla/command/mcrs_minecraft_vanilla_command/src/damage.rs` |
| The invulnerability flag of an entity | no code outside tests sets `Defence::invulnerable`; the player file has a field `Invulnerable` that no system reads | `grep -rn invulnerable crates/engine crates/vanilla --include='*.rs'` |
| Readers of `Changed<AttributeInstances>` in the interface | three run conditions: the crosshair, the health display and the draw gate of the slots | `grep -rn 'Changed<AttributeInstances>' crates/app --include='*.rs'` |
| Inserts of `AttributeInstances` | the spawn of a client entity, the join and the login of the local player, and the required component of a server player | `grep -rn 'AttributeInstances::new' crates --include='*.rs'` |
| The lint driver | `lints/` holds `mcrs_lint`, which resolves the parameters of each system through the compiler | `ls lints/src` |
| The prediction log | no crate outside `mcrs_minecraft_move_predict` depends on that crate; `walk` calls `tick_player` with no log. The search of the log tries each tick at which the server can have applied a kept change (`candidates.rs:281` to `:288`) | `grep -rl mcrs_minecraft_move_predict crates --include=Cargo.toml` |
| What `tick_player` writes in `PlayerState` | the body, the pose, the timers and the previous inputs; it only reads the key, the attributes, the sprint speed, the effects, the two flight rules and the item use | `grep -n 'out\.' crates/rules/physics/mcrs_minecraft_player_tick/src/tick_player.rs` |
| The pose of the local player | `on_set_entity_data` writes the received pose into `SyncedData` and into `LocalMotion` | `sed -n 37,69p crates/engine/client/mcrs_minecraft_client_player/src/local_motion.rs` |
| The key of a mob | `Mob::uuid` and the key in `MotionState` hold it. No body of the server has the component `EntityUuid`: only a player has it, and the spawn of a mob does not insert it (`mob_spawn.rs:111` to `:119`). `index_mob` observes the add of `Mob` and reads the field (`mob_index.rs:29` to `:33`) | `grep -rn 'mob.uuid\|EntityUuid(' crates/engine --include='*.rs'` |
| The motion row of an entity | `mob_row` computes it from the type data; an item, a falling block, a primed TNT and an experience orb take a fixed row. One field differs by side: the item spawner of the server sets `lifetime` to `None` (`spawn_motions.rs:46`). Only the expiry test of the pass reads the field (`motion_step.rs:329`, `:424`); the kernel does not | `grep -rn '\.lifetime\|lifetime: None' crates/engine crates/vanilla --include='*.rs'` |
| `Rest` | the variants `Candidate` and `Resting` each hold a second `Body` | `sed -n 4,9p crates/rules/physics/mcrs_minecraft_entity_tick/src/rest.rs` |
| The copies in `MobControl` | it holds `BodyRotation` and the `LookDefaults` that `AiBody::new` builds from the type data | `grep -n 'LookDefaults\|BodyRotation' crates/rules/mob/mcrs_minecraft_mob_control/src/mob_control.rs` |
| The run conditions of the client | `tick_entities` has `run_world_ticks`; `step_simulated_entities` has two `resource_exists` conditions and not that one | `sed -n 53,61p crates/engine/client/mcrs_minecraft_client_entity/src/plugin.rs` |
| The hit of `/damage` | `apply` takes the sequence from the length of `PendingHits` and pushes a `DamageRequest` itself | `sed -n 31,48p crates/vanilla/command/mcrs_minecraft_vanilla_command/src/damage.rs` |
| The health in the view of a mob | `publish_motion.rs:250` reads the health, in `MobPublish` | `sed -n 236,255p crates/engine/entity/mcrs_minecraft_engine_entity_motion_replication/src/publish_motion.rs` |
| `static_registry!` | the macro and `static_registry_core!` take no attribute; the keys generator writes the file of `EntityType` | `sed -n 1,6p crates/data/registry/mcrs_minecraft_static_registry/src/static_registry_core.rs` |
| `mcrs_minecraft_engine_player_state` | 14 entries in `src/`; `game_mode.rs` (192 lines) and `player_dimensions.rs` (29 lines) name neither the teleport nor the sprint. `loaded_client.rs:52` to `:77` and `game_mode.rs:41` and `:65` read `Vitals` | `grep -c 'Teleport\|Sprint\|Vitals' crates/engine/player/mcrs_minecraft_engine_player_state/src/*.rs` |
| `OwnAttributesSet` | its home is `mcrs_minecraft_engine_player_state`. Its one member is `send_own_attributes` of `mcrs_minecraft_engine_player` (`dim_player_plugin.rs:84`). The attribute crate depends on the home crate only for the edge `AttributeEdits.before(OwnAttributesSet)` (`mob_attributes_plugin.rs:39`). Three more crates name the set for an edge: the replication crate, `mcrs_minecraft_engine_player_death` and `mcrs_minecraft_vanilla_attributes` | `grep -rn OwnAttributesSet crates --include='*.rs'` |
| The game mode table | `abilities` of `game_mode.rs:82` to `:97` repeats the table of `Abilities::changed_to` and the two speeds of `Abilities::new`, both of `mcrs_minecraft_game_mode`. It has five call sites in three crates | `grep -rn 'abilities(' crates/engine --include='*.rs'` |
| `ClientOnGround` | `client_on_ground.rs` holds only the type, in 5 lines. Outside tests, only `movement.rs` of `mcrs_minecraft_engine_player` writes it (`:37`, `:134`, `:153`) | `grep -rn ClientOnGround crates --include='*.rs'` |
| The end of a spawn search | `finish_spawn_searches` sets only the `Transform`; it starts no teleport and sends no packet. It runs before `DamageSet::Collect` (`respawn_plugin.rs:46` to `:49`). `respawn_players` runs after `DamageSet::Report` (`player_death_plugin.rs:94` to `:100`) | `sed -n 41,55p crates/vanilla/player/mcrs_minecraft_vanilla_respawn/src/pending_spawn_search.rs` |
| The attributes in the prediction log | `Change::Attributes` holds a `MotionAttributes` and the sprint speed (`change.rs:19` to `:22`). `tick_player` reads `movement_speed` and `sneaking_speed` from that `MotionAttributes` (`tick_player.rs:265` to `:294`) | `grep -n 'movement_speed\|sneaking_speed\|sprint_speed' crates/rules/physics/mcrs_minecraft_player_tick/src/tick_player.rs` |
| The rotation of the local player | the `Transform` holds it. `apply_mouse_look` of the client application writes it in each frame (`input.rs:283` to `:298`), and the teleport packet writes it (`local_player_plugin.rs:89` to `:97`) | `grep -n rotation crates/app/mcrs_minecraft_client/src/input.rs` |
| The pose in the third-person view | `place_local_player_body` reads the pose of the `SyncedData` of the local player and writes it to the view body (`local_player_body.rs:94`, `:117` to `:119`). That pose is the received one, not the pose that `walk` selects in `LocalMotion` | `sed -n 89,120p crates/app/client/mcrs_minecraft_client_entity_view/src/local_player_body.rs` |
| The pass of the client | `step_simulated_entities` of `mcrs_minecraft_client_entity` builds the block view and calls `MotionStep::run`, a public system parameter of the motion crate. `motion_row` of `receive.rs:420` to `:428` gives a row only for the four types that the client steps | `sed -n 68,85p crates/engine/client/mcrs_minecraft_client_entity/src/simulated_step.rs` |
| A passenger | no crate has a component or a relation for a passenger or for a vehicle. `movement.rs` handles the vehicle move packet, and the player file keeps the vehicle as a value of the file | `grep -rln 'Passenger\|Vehicle\|Riding' crates --include='*.rs'` |
| The order of the two attribute sends | `send_own_attributes` and `publish_mob_attributes` both append to `TileEvents`. The edge `OwnAttributesSet.before(MobPublish)` of the replication crate fixes the order of their events | `grep -n TileEvents crates/engine/player/mcrs_minecraft_engine_player/src/send_own_attributes.rs crates/engine/entity/mcrs_minecraft_engine_entity_motion_replication/src/publish_mob_attributes.rs` |
| The game mode in the gate of a hit | `current_defence` of `mcrs_minecraft_engine_damage` and `/damage` read `PlayerGameMode`; no server code reads `Abilities::invulnerable` for a hit | `grep -rn '\.invulnerable' crates/engine crates/vanilla --include='*.rs'` |
| The count of a player | one `tick_vitals` counts for each entity, also a player, before the pass and inside `GameTickSystems` | `grep -n -B2 -A6 tick_vitals crates/engine/entity/mcrs_minecraft_engine_damage/src/damage_plugin.rs` |

Pull request #1290 merged the same-tick AI change, as commit `ee47a6d787`. AIT-LAG-013 of
`docs/spec/entity-ai-timing.md` says: a decision of the AI reads the blocks that the physics of the
same mob reads. A block write of the tick is visible from the next tick. At commit `a8989180b1` the
AI runs after `TickSet::ClientInput` and before `TickSet::Simulate`, reads blocks through
`WorldView`, and still writes `MobIntent`.

## Maintainer determination

These are the maintainer's. The maintainer amended determinations 3 and 5 in the review of step
3. The first text said: "`MotionState` is split by writer. Each system writes only its own
components", and "A write to another entity goes through one write queue. One serial system
applies the queue after the pass, in sorted order".

1. Physics runs as one parallel pass. It serves 100,000 mobs in one dimension world.
2. The body grid is rebuilt after each pass. Nothing keeps it up to date incrementally.
3. `MotionState` is split by owner. Each component has one owner: one plugin, with a fixed set
   of systems that write it in a fixed order. No code outside the owner writes it.
4. One step path serves every kind of body.
5. A write to another entity is a request to the owner of the component. The owner applies the
   requests serially, in the order of the game, at fixed points of the tick.
6. Players are in the body grid like other bodies.
7. A bench at 100,000 mobs proves the budget.
8. Logic without Bevy is a function over borrowed data: references, slices, iterators and small
   read traits. A Bevy query item passes straight in. No table, roster or snapshot copies ECS data
   so that a kernel can avoid a query.
9. An optimization does not make the code or the mental model more complex.
10. A dimension is one world. There are no cells, halos or shards in it. What crosses worlds goes
    through `DimInput` and `DimOutput`.
11. A command reads the world after the effects of each earlier command of the same tick, as in
    the game. A data pack function is a script in the game. An effect of a command that applies in
    a later phase is a defect, and no specification records it as a deviation. The maintainer
    ruled this in the review of the twelfth text.

## Proposal

### State

Each value has one class from the skill `bevy-ecs`. This table is a proposal of the author.

| Value | Class | Owner | Cost |
|---|---|---|---|
| `Body`, `Gait`, `Orientation`, `NoGravity`, `Travel` | authoritative | the motion plugin | none |
| `PlayerGait`: the pose, the timers and the previous inputs of the local player | authoritative | the motion plugin, from step 3b | none |
| `Age` | authoritative | the motion plugin on the server; the visual tick on the client | none |
| the entity type of an entity | authoritative, set at the spawn | none after the spawn | one key for each entity |
| the motion row of an entity | derived from the entity type | one function, called at each step, from commit 14 | one `match` for each stepped body |
| `Health`: the health and the absorption | authoritative | the damage plugin | none |
| `HurtTimers`: the last amount, the damage cooldown, the hurt time | authoritative, with a count | the damage plugin | each count system visits only the entities that count |
| `Dying`: the death time | authoritative count; the component exists exactly while the health is 0 or less | the damage plugin | one structural change for each death and for each revival |
| the gate of a hit: the immunity and the invulnerability | derived | the damage plugin computes it at each hit | one table row and one read of the game mode for each hit |
| `Defence`: the armor, the toughness, the resistance | derived | the damage plugin computes it for each hit that the gate accepts | two attribute reads for each accepted hit |
| the immunity of each entity type | materialized from the registries | the damage plugin | one build for each change of the registries |
| the state of the AI of a mob | authoritative, private to the AI crate | the driver of the mob | none |
| `Steering`: the input of the mob and its wanted rotation | authoritative | the driver of the mob | none |
| `LocalInput`: the keys and the wanted rotation of the local player | authoritative | the input plugin of the client, from step 3b | none |
| crowd hit with its candidate list, removal | temporal facts of one tick | the pass appends to the outbox | capacity is kept between ticks |
| hit, body request, player request | requests to the owner of a component | the lists of the owners | capacity is kept between ticks |
| `Movers` | materialized work queue for replication | the motion plugin | one entry for each body that moved or took a request |

`StepOutcome` stays a component, because its readers read it for each stepped body in each tick. On
the server they are `decide_falls`, `step_items` and `publish_motion`. A message would carry one
entry for each body. It holds the start position and, from commit 11, the field `path` with the
`MovePath` of the step. It holds no
position after the step: `Body` has that fact. It holds no tick stamp: commit 16 deletes
`stepped_at` and `is_of`. The motion plugin is the one owner of the component: `spawn_body` and the
pass write it, as section "Components and owners" states. Change detection of `StepOutcome` cannot
tell "stepped in this tick", because the pass writes the component with `set_if_neq`. The one test
is `ticked` over `Age`, on both sides (see "The step test").

### Tick phases

The phases are those of `TickSet`. The sync points are the ends of the phases.

1. **`DomainInput`**: spawns, block-place wake (`StirredTiles`). The commands run before this
   phase, in `FixedPreUpdate`, after `DimInboxDrain::After` and after the dispatch of the inbound
   packets. A command pushes a hit or sends a request to an owner. After each command with an
   effect, the command executor runs the schedule `CommandSettle`, in which each owner applies what
   the command sent. So the next command reads the result (determination 11). Section "The effects
   of a command" states it.
2. **`ClientInput`**: the accepted moves of the players, then the hits of the attack packets. The
   damage plugin applies the hit list in its order, which is the order of the packets
   (ATK-ORD-002). The hits of the commands are already applied. Then
   `apply_early_body_requests` and `apply_player_requests` apply what the hits sent. These apply points
   have no gate: a packet hit applies also in a frozen tick and in a paused game.
   Then `count_timers` runs for each entity that is not a player, in the public set
   `DamageSet::Count`, inside `GameTickSystems` and with the freeze gate `tick_runs_normally`
   (DMG-ORD-001 step 1).
3. **AI**, after `ClientInput` and before `Simulate`: `decay_steering` decays the input of each
   mob that ticks and is not dying, and then the AI writes its own `Steering`. It reads blocks in place, as the pass does.
   The effect tick of a later domain runs before the AI (PHY-ATT-004).
4. **`Simulate`, rebuild**: one system computes `BodyGrid` from every body, players included.
5. **`Simulate`, pass**: `par_iter_mut` over the bodies. Each entity reads the grid and the
   blocks, writes only its own components, and appends to the outbox.
6. **`Simulate`, drain**: one system appends the outbox to the write queue, and despawns the
   removed entities in one batched structural change. It sorts the removals by key first, so
   the entity ids that Bevy gives later do not depend on the count of threads.
7. **`WorldWrite`, block phases**: `BlockSimulationSet`, as today. It runs before the apply step.
   No rule of the specifications needs another order (PHY-BLK-001 only puts block writes after the
   pass).
8. **`WorldWrite`, apply step**: the sets `DamageSet::Collect` to `DamageSet::Apply`. The apply step
   sorts its part of the queue, then applies it. The readers of `Damaged` and `Died` run in
   `DamageSet::Report`. Then `count_player_timers` counts for each player, in `DamageSet::PlayerCount`,
   inside `GameTickSystems` and with no freeze gate (DMG-PLR-002, DMG-DTH-003). Then
   `apply_body_requests`, `apply_player_requests` and `apply_health_requests` run, before `Project`.
9. **`WorldWrite`, merge point**: the grants of the AI proposals (AIT-CPL-002) and the claim
   arbitration (PHY-CMP-017). Grants and claims are not entries of the write queue. This RFD
   does not build them.
10. **`Project` and `Output`**: replication, as RFD 57 states.

The maintainer said "rebuilt after each pass". The author reads it as one rebuild between two
passes, and places the rebuild at the start of `Simulate`: after the pass of the previous tick and
after the inputs of this tick. Two reasons make this place necessary:

- PHY-CMP-021: the pass reads a player after the moves that the server accepted in this tick.
- A spawn or a teleport of this tick is in the grid of this tick.

The apply step does not read the grid. A crowd hit carries its candidate list from the pass
(DMG-CRW-002).

The pass reads the block storage in place, and no copy is made. A block write of the tick is a
`BlockSetRequest`, and `run_block_simulation` applies it in `WorldWrite`. So from `DomainInput` to
the end of `Simulate`, the storage holds the blocks at the end of the previous tick. That is the
state that PHY-CMP-009 names. The AI and the pass read the same blocks, as AIT-LAG-013 asks.

### Components and owners

This section is a proposal of the author, on the ruling of the maintainer: authoritative state has
one owner (RFD 2), and the owner is one plugin.

- The owner has a small, fixed set of systems that write the component, in a fixed order.
- No code outside the crate of the owner writes the component. Each other source sends a
  request.
- The stored component is current after each step of the owner. A reader takes it with a plain
  query, and needs no function to see a request.

The compiler holds the rule. Each component is its own type of the crate of the owner, with private
fields, public read functions and mutators that are `pub(crate)`:

```rust
#[derive(Component, PartialEq)]
pub struct Health {
    state: HealthState,
}

impl Health {
    pub fn state(&self) -> &HealthState;
    pub(crate) fn new(state: HealthState) -> Self;
}

#[derive(Component)]
pub struct Body {
    state: BodyState,
}

impl Body {
    pub fn state(&self) -> &BodyState;
    pub(crate) fn step(&mut self) -> &mut BodyState;
}
```

An owner never marks a change that it did not make. The two forms above are the two ways:

- **Compare, then write.** The owner computes the new value on a copy and writes it with
  `set_if_neq`. The component has no function that lends `&mut`. Each owned component of the damage
  plugin and `Attributes` have this form, so `Changed<Health>` is a real change of the health.
- **Lend to the kernel.** A component that the kernel of a mob writes in each step lends its
  value: `Body`, `Gait`, `Orientation` and `Rest`. `Moving` holds that borrow, so no body is
  copied. The owner calls the function only for a body that it steps or that a request changes.
  No reader takes these components with `Changed`.
- No owned component has a general `state_mut` that each system of the owner calls on each visit.
- No macro generates these types. Each one is plain code of a few lines, and a reader finds each
  name with a text search. The macro rule of the skill `rust-style` allows no such macro.

A reader takes the component with a plain query, `Query<&Body>`. `Query<&mut Body>` compiles in each
crate, but only the crate of the owner can change the value. The constructor is `pub(crate)`. The
type has no `Clone`, `Default`, `Reflect` or `Deserialize`, so no other crate can make a value. A
spawner calls a function of the owner crate, which uses `insert_if_new`:
`spawn_body(&mut EntityCommands, ..)`, `spawn_health` and `spawn_attributes`. No bundle with an
owned component leaves the owner. `spawn_body` takes no key, because the key of a body is not a
value of the motion plugin. It inserts no `Age`, because the owner of `Age` is different on each
side. `Body` requires `Age`, so a body of a spawner that gives no age gets `Age::new(0)`.
`BodyStart` holds each start value, the flag `no_gravity` included, so a spawner sends no request
after the spawn.

This is the one shape of the project. The tenth text had two generic wrappers, `Motion<T>` and
`Vital<T>`. The maintainer ruled both out: no generic wrapper exists. In this text, an owned
component is a component of this shape.

| Owner crate | Owned components |
|---|---|
| `mcrs_minecraft_engine_entity_motion` | `Body`, `Gait`, `Orientation`, `NoGravity`, `Travel`, `Rest`; `PlayerGait` from step 3b |
| `mcrs_minecraft_engine_damage` | `Health`, `HurtTimers`, `Dying`, `HitRecord`; `Air` with its feature |
| `mcrs_minecraft_engine_mob_attributes` | `Attributes` |

- An owned component holds one value of the rules layer in its private field. The
  kernels of the rules crates work on these values, and `Moving` borrows them. So the rules types
  need no `Component` derive, and no rule of the layers changes.
- A component and the value inside it cannot have one name, because a reader imports both. Each
  value that an owned component holds takes the suffix `State`. In `mcrs_minecraft_motion_state`:
  `BodyState`, `GaitState`, `OrientationState` and `TravelState`. In `mcrs_minecraft_entity_tick`,
  where `Rest` is today (`rest.rs:4`): `RestState`. In `mcrs_minecraft_player_motion_state`:
  `PlayerGaitState`. In `mcrs_minecraft_damage`: `HealthState`, `HurtTimersState`, `DyingState`
  and `HitRecordState`. `NoGravity` holds a `bool`, and `Air` holds an integer. Commit 5 gives the
  values of the damage crate their names, and commit 10 those of the motion crates. The kernels
  take the values, as they do today.
- In the crates of this RFD, the suffix `State` has this one meaning: the value that an owned
  component holds. Two types of today have the suffix with another meaning, and each gets a new
  name. Commit 7 renames the component `TeleportState` of `mcrs_minecraft_engine_player_state`
  (`teleport.rs:30`) to `TeleportSync`. Step 3b renames the kernel input `PlayerState` of
  `mcrs_minecraft_player_motion_state` (`player_state.rs:8`) to `PlayerMoving`, beside `Moving` of
  a mob. `MotionState` and `EntityState` go in commit 11. The new state of the AI has the name
  `AiMemory`. `PlayerFileState`, `MobAiState` and `PathState` are outside the reach of this rule:
  no owned component holds them, and this RFD does not rename them. The two new names can change
  in review; the suffix rule does not.
- `Attributes` holds `AttributeInstances` of `mcrs_minecraft_entity_attribute` and has the same
  shape.
- The shape replaces the sentence "No wrapper type exists" of the first text.

No type closes these holes, and the review holds them:

- `mem::swap` of two owned components of one type, through `get_many_mut` or through two queries,
  moves a value from one
  entity to another;
- `take::<T>()` on one entity and an `insert` of the taken value on another entity moves a value
  the same way, with no constructor;
- a `remove` of an owned component and then the spawn function of the owner gives an entity a new
  value;
- `Mut::set_changed()` compiles in each crate. It changes no value, but it makes `Changed<T>` true
  for a reader. So does a mutable deref that writes nothing;
- `StepOutcome` and the commands have public fields, because a crate below the owner holds them;
- `Transform` of a player has public fields until step 6, which comes directly after step 3b;
- `Age` is a type of `mcrs_minecraft_motion_state`, a crate of layer 4, because crates of layers 4
  and 7 query it and its owner differs by side. Its field is private. It has `get()`, `advance()`
  and the constructor `Age::new`, and each is public: the two owners are in two crates above it. It
  has one owner crate on each side (see "The client"), and the check `component-owner` holds that
  rule.

The end of the generic wrapper changes no hole. `mem::swap` needs only two mutable borrows, so it
compiles for two components with private fields as it did for two wrappers. One point changes: the
guard is now one type for each component, so the review checks the shape of each new type, and
the list of `component-owner` has one line for each type and no pattern line.

No public function of an owner crate takes mutable access to an owned component, and no public
system parameter of an owner crate holds it. So no crate outside the owner can run a step.

A step needs the blocks of its side. On the client they are `ColumnStore` of
`mcrs_minecraft_client_column_cache` with `ClientPhysicsTables` of `mcrs_minecraft_client_session`,
and the motion crate cannot depend on a client crate. The motion crate names one trait for this one
aspect, as AGENTS.md asks for a kernel that reads the world. The code below is an outline.

```rust
pub trait BlockSource: ReadOnlySystemParam {
    fn lend(source: &SystemParamItem<'_, '_, Self>, pass: impl BlockPass);
}

pub trait BlockPass {
    fn run<W: CollisionWorld + Sync>(self, blocks: &W, tables: &Tables);
}
```

- `BlockSource` is a visitor. `lend` calls `run` of the pass with the collision world and the
  physics tables of the side. When the side has no blocks yet, `lend` does not call the pass.
- A lent type with a lifetime cannot own the dimension view of the server. So the source calls
  the pass, and it returns no value.
- The pass and the local step are private systems of the motion crate, generic over
  `S: BlockSource`. The motion plugin takes the source as its type parameter and adds the systems.
  It has no default source.
- Two types of production code implement the trait, which is the reason that RFD 51 asks for.
  The server implements it in `mcrs_minecraft_engine_physics`, over `WorldView`. The client
  implements it in `mcrs_minecraft_client_entity`, over `ColumnStore` and `ClientPhysicsTables`.
- The trait has no other aspect. The side is a value of the plugin. The key, the entity type and
  the `Age` of a body are columns of the query of each side (see "The client").
- Today the caller of `run` also gives the crowd rule and the tick. `Crowding` is a type of the
  motion crate. It becomes a resource and a command: its one source is a system of the host, and
  its default is no crowd rule. On the server, `mcrs_minecraft_engine_physics` computes it from
  the game rules and its crowd damage type when they change. The client keeps the default.
- The tick has one truth on each side, and the pass makes no copy of it. The system of the server
  reads `BirthClock` of `mcrs_minecraft_engine_tick`, with a dependency on that crate. The edge
  keeps the layers: that crate is in layer 5, it depends only on `bevy_ecs`, and the damage, mob,
  AI and physics crates depend on it today. On the
  client the tick is `MotionTick` of `mcrs_minecraft_client_entity`, which that crate advances
  before the pass. It moves into the motion crate with its advance system. The pass reads it for
  the random stream of a step. Its two other readers of today, `burn_fuses` and
  `remove_spent_entities`, test `is_of` with it. From commit 16 they test `ticked` and read no
  tick.
- `MotionStep` of today goes in commit 11, and step 3b adds no `LocalStep`. The ninth text had both
  as public system parameters. A system of another crate could then run a step at a wrong place of
  the schedule.

The crates of the owners depend in one direction: the motion plugin reads the components of the
damage plugin and `Attributes`, and neither the damage plugin nor the attribute plugin names a
component of the motion plugin.

- The attribute crate is the lowest of the three. The damage crate depends on it from commit 14.
  The mob crate depends on the damage crate. `mcrs_minecraft_engine_player_state` reads the health,
  so it depends on the damage crate from commit 5.
- So the attribute crate depends on none of these crates. Today it depends on the player state
  crate, only to name `OwnAttributesSet`, and on the mob crate.
- The set `AttributeEdits` names no consumer. Each consumer puts its own set after
  `AttributeEdits`, in its own crate.
- `OwnAttributesSet` stays in `mcrs_minecraft_engine_player_state`. The attribute crate does not
  name it after commit 9, so its home makes no cycle.

- `StepOutcome` stays in `mcrs_minecraft_engine_entity_motion_state`, below the owners. `BodyGrid`
  is a type of the rules crate `mcrs_minecraft_body_grid`.
- Today the damage apply reads two values from `MotionState`: the key and the position of the
  target. The key is `EntityUuid`. The position has two uses: the grid row of a dead body for the
  crowd count, and the field `Died::position`. DMG-CRW-002 now gives each crowd hit its candidate
  list. Each hit entry holds the position of its target, which the caller of the push function
  gives (see "`Damaged` and `Died`"). So the apply reads no position and no box from a component,
  and it names no component of the motion plugin. The seventh text put the position after the
  step into `StepOutcome`, as a copy of 24 bytes for this one reader. That copy was a duplicate of
  `Body`, and it does not come.
- `Knockback` is a value type of the rules crate `mcrs_minecraft_damage`. A body request does not
  hold it: the attack crate computes the push from the stored velocity and sends the difference as
  an `Impulse`. The knockback formula is in `knockback.rs` of that crate, and `push` of the attack
  crate composes it. `push` moves there; its inputs `Footing` and `KeyedStream` are in layer 4.
  The motion plugin and the attack crate both call it.
- The open data stays in `mcrs_minecraft_engine_entity_motion_state`: the body requests,
  `StepOutcome`, `MotionHold` and the system sets. `MotionKind` stays there until commit 14 deletes
  it.
- `Steering` has one home: the rules crate `mcrs_minecraft_motion_state`, where it is today. The
  kernel borrows it, so no crate of layer 5 can hold it. That crate has no `bevy` feature today.
  Commit 3 adds the feature, which derives `Component` on `Steering`.
- The player motion plugin is in `mcrs_minecraft_engine_player_state`. That crate is below
  `mcrs_minecraft_engine_player_flow` and `mcrs_minecraft_engine_player`, and it holds
  `TeleportState` and `PlayerSprinting` today.
- On the client, `mcrs_minecraft_client_player` and `mcrs_minecraft_client_world` depend only on the
  rules crate `mcrs_minecraft_damage` today. After step 3 they depend on
  `mcrs_minecraft_engine_damage` and on `mcrs_minecraft_engine_mob_attributes`. All are crates of
  layer 5.
- Each of these two owner crates has two plugins. The request plugin holds the component, its spawn
  function, the request message and the apply function. The other plugin holds each system of the
  server. The client adds only the request plugin, so no server system comes into the client.

| Component | Owner plugin (crate) | Its systems that write, in the order of one tick |
|---|---|---|
| `Body`, `Orientation`, `NoGravity`, `Travel` | the motion plugin (`mcrs_minecraft_engine_entity_motion`) | `apply_early_body_requests` after the packet phase; the pass; `apply_body_requests` in `WorldWrite`; `apply_early_body_requests` in `CommandSettle`, after a command. For the local player of the client, the local step takes the place of the pass |
| `Gait`, `Rest`, `StepOutcome`, `Movers` | the motion plugin | the pass; `apply_body_requests` sets `Rest` to awake and appends its targets to `Movers`; `spawn_body` sets the first `StepOutcome` |
| `PlayerGait`, from step 3b | the motion plugin | `apply_local_requests`; the local step |
| `Age` | on the server, the motion plugin; on the client, the visual tick plugin (`mcrs_minecraft_engine_entity_visual`) | on the server, the pass; on the client, `tick_entities`. The pass of the client only reads it |
| `BodyGrid` (resource) | the motion plugin | the rebuild |
| `Health`, `HurtTimers`, `Dying` | the damage plugin (`mcrs_minecraft_engine_damage`) | `apply_health_requests` and the apply of the hits, at each of their two call points of the tick; the apply of the hits also in `CommandSettle`, after a command; `count_timers`, before the AI, for an entity that is not a player; `count_player_timers`, in `DamageSet::PlayerCount`, after the apply of `WorldWrite`; `clamp_health`, only on the server, in `DamageSet::Clamp` |
| `HitRecord`: the last accepted hit, its tick and the strike count | the damage plugin | the apply of the hits, at each of its call points |
| `TeleportSync` (`TeleportState` of today), `PlayerSprinting` and the `Transform` of a player | the player motion plugin (`mcrs_minecraft_engine_player_state`) | the packet observers `handle_player_command` and `handle_accept_teleportation`; `process_movement`; `apply_player_requests` at its three call points of the tick and in `CommandSettle`, after a command; `teleport` |
| `Attributes` (holds `AttributeInstances`) | the attribute plugin (`mcrs_minecraft_engine_mob_attributes`) | `apply_attribute_edits`, from `AttributeEdit` messages, on both sides; on the server also in `CommandSettle`, after a command |
| `EntityUuid`, `EntityType` of a server body | none after the spawn | the spawner of the server inserts both |

Five components are commands. A command is a request that stays: its one source writes it, and
the owner of the state reads it. It is open by design, because its source is a plugin point:

| Command | Its one source | Read by |
|---|---|---|
| `Steering` (`mcrs_minecraft_motion_state`) | the driver of the mob: `think_mobs<A>` with the AI of the game or of a host | the pass, in each step |
| `OrbTarget` (new, `mcrs_minecraft_engine_entity_motion`): the target position of an orb | the receive system of the client | `step_orb_targets` of the motion plugin of the client, before the pass |
| `OrbTurn` (new, `mcrs_minecraft_entity_visual`): the target rotation of an orb | the receive system of the client | `step_orb_turns` of the client, which turns the visual `Motion` |
| `MoveRules` (new, `player_motion_state`) | a system of the host | the local step and the server code that checks a move |
| `LocalInput` (new in step 3b, `player_motion_state`) | the input plugin of the client; a bot adds its own plugin in place of it | the local step, in each step |
| `MotionHold` (`engine_entity_motion_state`) | the replication plugin, for a body that waits for its first announce | the pass, the AI and `count_timers` |

Each writer of today that is not a system of the owner becomes a request:

| Writer of today | Request | Applied by |
|---|---|---|
| `apply_entity_writes`, from `knock_back.rs` for a mob | a body request: knockback | the motion plugin |
| the client: `MovedEntity` of `receive_movement.rs:294`, which sets the position (`:332`, `:358`), the velocity (`:411`) and the on-ground flag (`:389`) | a body request of an absolute kind: position, velocity, on-ground flag | the motion plugin of the client |
| the client: `receive_movement.rs:253`, which adds an impulse to the velocity that it reads | a body request of a relative kind: impulse | the motion plugin of the client |
| the client: `receive_movement.rs:182` to `:196`, a teleport that reads the position and the velocity of the body for its relative flags. For an orb it reads the target of the interpolation, which becomes `OrbTarget` | a body request of a relative kind: teleport, with the flags of the packet | the motion plugin of the client |
| the client: `receive.rs:235`, the `NoGravity` flag of the entity data | a body request of an absolute kind: `NoGravity` | the motion plugin of the client |
| the client: `orb_interpolation.rs:84` | none: `OrbTarget` and `OrbTurn` are the commands. The motion plugin steps the position, and the client steps the rotation | |
| the AI: `MobIntent` | none: `Steering` is the command | |
| `sprint_attribute_plugin.rs:31`, `creative_range_plugin.rs:51` | an `AttributeEdit` | the attribute plugin |
| `send_own_attributes.rs:21`, `:80`, which take the dirty mask | none: they read the `AttributeChanged` messages, and the mask goes | |
| the client: `receive.rs:270`, `attribute_packets.rs:54`, `local_player_plugin.rs:221` | an `AttributeEdit` that replaces an instance, or that puts or removes one modifier | the attribute plugin of the client |
| the client: `attribute_packets.rs:47`, the respawn that keeps no modifier | an `AttributeEdit` of a new kind: clear each modifier of the entity | the attribute plugin of the client |
| the client: `attribute_packets.rs:26`, the login that inserts new instances over the old ones | an `AttributeEdit` of a new kind: reset each instance to the base of the type | the attribute plugin of the client |
| the inserts of a new entity: `client_entity/src/receive.rs:130`, `joined_game_packets.rs:110` | none: they call `spawn_attributes` of the owner | |
| the required component of a server player, `player_attributes_plugin.rs:12` | none: the registration moves into the attribute plugin, which can call the constructor | |
| `respawn_players.rs:35`, for the health | a health request: reset | the damage plugin, in `apply_health_requests` |
| `persistence.rs:240`, which inserts the loaded `Vitals` | none: it calls `spawn_health` of the owner with the values of the save | |
| the client: `health_packets.rs:34`, `:53`, `:84`, `player_killed.rs:22` | a health request: set | the request part of the damage plugin, on the client |
| `knock_back.rs:204`, which stops the sprint of the attacker | a player request: sprint stop | the player motion plugin |
| `player_order.rs:139` (an exclusive system), `respawn_players.rs:38`, `:39`, `:103` | a player request: placement, sprint | the player motion plugin |
| `pending_spawn_search.rs:41`, which sets only the `Transform` today | a player request: placement. It also starts a teleport and sends its packet, which is new behaviour | the player motion plugin |
| `movement.rs:152`, `:217`, `:249` and `player_sprinting.rs:28` | none: they become systems of the owner | |

`death_screen_plugin.rs:334`, `local_player_plugin.rs:283` and `persistence.rs:1436` are test code.
So are `frame_target.rs:127` and `:153` of `mcrs_minecraft_client_world`, which spawn a player with
`AttributeInstances`. A test makes a value through `spawn_attributes`, as a spawner does. The author
found these writers with a search for a mutable borrow of each type and for each call of a
constructor. No command of today writes a body: `set.rs` only reads `MotionState`.

**The apply of body requests.** `apply_body_requests` is serial. It visits only the targets of the
requests, never each body, so a tick with no request costs one test. It applies a request to each
target that has a body: a body that the pass steps, a body that it holds, a body in a
section that is not loaded, and each body in a frozen tick (ATK-KB-005). It sets `Rest` of the
target to awake. So no request waits for a step, and the stored `Body` is current after each run. A
test of a knockback in a frozen tick is necessary (experiments ATK-E1 to ATK-E6 and ATK-E9 of
`player-attack.md`).

- The server has two call points in the schedule: after the hits of the packet phase, and in
  `WorldWrite`. The client has one, after its receive systems.
- A command is the third source. Its effect sends a `BodyRequest`, as each other source does. The
  executor then runs `CommandSettle`, in which `apply_early_body_requests` is a system. So a later
  command of the same tick reads what an earlier command set, as in the game (determination 11).
  No command writes a body today, so the first such command is the first source of this path.
  Section "The effects of a command" states the schedule.
- A request whose entity has no body yet, for example an entity of the client in the frame of its
  spawn, waits. Each request has the field `attempt`, `First` or `Waited`. The early call point of
  the server, after the packet phase and in `CommandSettle`, keeps a miss unchanged. The last call
  point of a tick, in `WorldWrite` on the server and after the receive systems on the client,
  marks a first miss `Waited` and drops a second miss. So a request waits at most to the last call
  point of the next tick, and the list has a bound.
- A request whose entity is gone is dropped.
- The apply function applies each request of a target, in the sorted order of section "The write
  queue". It removes no request. The ninth text let a position, a velocity and a rotation replace
  the earlier request of the same kind. An impulse then lost the velocity before it, or was lost
  itself.
- A kind is absolute or relative. An absolute kind sets a field to a value of the request: a
  position, a velocity, the on-ground flag, `NoGravity`, a rotation. A relative kind reads the
  stored value at its apply: an impulse, which a knockback also sends, and a teleport with relative
  flags. So a relative
  request builds on each earlier request of the target, and an absolute request overrides them.
- A source never computes a request from the stored body. The stored body does not have the
  requests that wait for the next call point. A source that needs the current value sends a
  relative kind, and the owner computes the result.
- The list has a bound: the requests of one tick.
- `apply_body_requests` appends each target that it changed to `Movers`. Today the collection after
  the pass replaces the list. After step 3 one system clears the list at the start of each tick,
  each writer appends, and one system before `Project` sorts it and removes the second entry of a
  target. These two systems have no run condition, so they also run in a frozen tick. So the
  replication also sends a change of a held body or of a body in a frozen tick.

Section "The write queue" states the order of the requests.

**Readers.** The AI, the rebuild, the pass and the replication read the stored components. A
command of this tick and a knockback of the packet phase are in `Body` before the AI runs
(AIT-RFX-006), so no latency exists there. A knockback of the apply in `WorldWrite` is in `Body`
before `Project`. `publish_motion` then sends its velocity in the same tick, through the strikes
of the tick, as it does today (ATK-KB-005). Today `apply_entity_writes` runs at the same two
places.

**A player.** The server holds no velocity of a player: no code inserts `Velocity` on a player, so
the optional borrow in `knock_back.rs:43` never matches, and the slow of the attacker in
`knock_back.rs:204` never runs. The client owns that velocity. So no owner row and no request exist
for it.

- The knockback of a player writes no component. The attack crate reads the hit report, computes the
  push from a zero velocity with the one knockback function, and sends `set_entity_motion` to the
  own client. It does so today.
- The player motion plugin owns `TeleportSync`, `PlayerSprinting` and the `Transform` of a player.
  Its crate is `mcrs_minecraft_engine_player_state`. The systems `process_movement`, `teleport`,
  `handle_accept_teleportation` and `handle_player_command` move there or stay there, and none is
  `pub`. Today `process_movement` is public. The schedule order against `VoxelUpdateSet` moves to a
  public system set.
- A player request is a placement or a sprint stop. `apply_player_requests` has three call points,
  with no gate on movement. The first is in `FixedPreUpdate`, after `DimInboxDrain::After`, where
  `obey_orders` runs. So a placement of an order is in the `Transform` before `process_movement`,
  and its pending teleport rejects an old move, as today. The second is after the hits of the packet
  phase. So the sprint stop of an attacker acts in the tick of the attack, as today. The third is in
  `WorldWrite`, after `respawn_players`. The sprint stop holds the change tick that the attack
  packet read, and it acts only when the sprint state did not change after it.
- A respawn sends a health request and a placement request. `apply_health_requests` also runs at the
  third call point, so both act in the tick of the respawn, as today.
- `mcrs_minecraft_engine_player_state` has 14 entries in `src/` today. `movement.rs` and the file of
  the requests make 16, above the limit of 15 of the check `wide-directory`. Commit 7 does two
  steps of the redesign of RFD 51, in its order. None is a merge for the count.
  1. Delete `abilities` of `game_mode.rs`. It repeats the game mode table and the two speeds of
     `Abilities` of `mcrs_minecraft_game_mode`. Each of its five call sites builds the packet from
     `Abilities::new` and the flying flag. The rule of that flag is one small function of
     `mcrs_minecraft_game_mode`, beside `Abilities`: a spectator always flies, and a mode that
     cannot fly never flies. `game_mode.rs` stays.
  2. `ClientOnGround` joins its one writer. `movement.rs` moves into this crate, and the type of
     `client_on_ground.rs` moves into that file. A reader follows the type and its writer together.
  The count: 14, plus `movement.rs`, plus the file of the requests, minus `client_on_ground.rs`,
  is 15 after commit 7. That is the limit, and the check passes. `own_attributes_set.rs` stays.
- A placement request sets the `Transform`, starts the teleport and sends its packet. The source
  does not read the `Transform` back.
- The end of a spawn search sets only the `Transform` today. As a placement request, it also starts
  a teleport and sends the position packet. Commit 7 names this change of behaviour, with a test.
  The client of a player that waits for its spawn gets one more position packet, which it accepts.
- `TeleportState` has private fields today. Commit 7 gives it the name `TeleportSync`, and its
  three mutators become `pub(crate)`.
  `PlayerSprinting` gets a private field. The save reads them through the value, and the load is a
  placement request.
- The type guard for `Transform` comes with step 6, which gives the position its one component.

**`Steering`.** The driver of the mob owns the input. The steps of PHY-ORD-002 step 4 run in the
order of the game. First `decay_steering` multiplies the sideways and the forward input by `0.98`.
Then `think_mobs` runs the AI, which sets values. Both systems are in `MobAiSet`, and
`think_mobs` runs after `decay_steering`. The decay is a step of the entity tick, not of the AI
(PHY-INP-026). So `decay_steering` visits each mob with `Steering`, in parallel, and decays the
input in each tick in which the mob ticks. The pass reads `Steering` in each step. It keeps no
copy, and it uses no change detection for the input. In the bench scenes no AI system runs, and
`TestScene::steer` is the stand-in that decays and sets. The scene "At rest, with input" is the
one scene with `think_mobs`.

- The operation `wait` sets only the forward input to 0 (PHY-ATT-002). The sideways input and the
  mob speed keep their values, and the sideways input decays on, as in the game.
- The AI does not run for a mob in the dying state or with `Travel` closed. `decay_steering`
  decays the input of a mob with `Travel` closed, because the mob ticks (PHY-INP-026). It skips a
  mob in the dying state: no step reads that input again (PHY-ORD-019). The pass does not read
  `Steering` for these mobs (PHY-ORD-016).
- `Steering.wanted` is a `WantedRotation`. The pass sets the yaw, the pitch and the head yaw of
  `Orientation` to it. The AI makes the wanted values from the current `Orientation` in each of its
  steps. The body yaw comes from the body turn of the pass.
- The flying move control adds a field: set, clear or keep `NoGravity`. The pass applies it. A
  `parrot` that waits commands "clear" in each step, so a flag from a command of this tick is
  clear after the pass of this tick, as in the game (PHY-ATT-002).
- The move control of a `ghast` adds a field: the added velocity. The kernel adds it after the
  cutoff of PHY-ORD-002 step 3.

**The body turn** (GOAL-CTL-006 of `mob-goals.md`) is a step of the pass, after the kernel. It is the
function `turn_body` of `mcrs_minecraft_entity_tick`, beside the entity step. It runs for each living body whose type has a head yaw
limit, also in the dying state or with `Travel` closed. The limit is type data, which the pass reads
through the entity type. The count stops at 20, where the result does not change. Today the body
turn runs in the next AI step, and never for a dead mob. Today `MobControl` of the AI holds
`BodyRotation`, the state of the body turn. Commit 12 takes it out: the state is two fields of
`Gait`, and `MobControl` keeps no copy.

- The body turn is a step of the server pass only. The client computes its own body yaw
  (GOAL-CTL-009), so the pass of the client does not turn a body.
- Known limit: no entity has passengers yet, so the turn has no step 2 of GOAL-CTL-006 (a mob as
  the first passenger stops the turn). Step 2 comes back with passengers.

**The health and the timers.** Today one component `Vitals` holds three kinds of data, and each kind
has its own
writers and its own readers. So each count of a timer is a change for a reader of the health. Step 3
splits it by kind into three owned components of the damage plugin. `Vitals` and its `bevy` derive
go. The three values inside are types of the rules crate `mcrs_minecraft_damage` with no `Component`
derive (see "Components and owners").

| Component | Holds | Written by | Size |
|---|---|---|---|
| `Health` | the health, the absorption | a hit, a heal, a health request | 8 bytes |
| `HurtTimers` | the last amount, the damage cooldown, the hurt time | a hit sets; the count systems count down | 8 bytes |
| `Dying` | the death time | the owner inserts it when the health becomes 0 or less, and removes it when the health becomes more than 0; the count systems count up | 1 byte, only in the dying state |

- The hurt time stays on the server, because the save keeps it (DMG-HIT-006). No other server code
  reads it.
- The kernel `hurt` takes the health, the timers and the hit record, and returns whether the entity
  died. The plugin then inserts `Dying` through a command. That is one structural change for each
  death, not a change on a hot path. Inside one apply, a later hit and the crowd count see the
  death through the health and through the list of the dead that the apply keeps, as today
  (DMG-CRW-002). A sync point
  follows each apply of the hits and each `apply_health_requests`. So `Dying` is current before
  each count system, the AI, the pass and `Project`.
- The existence of `Dying` follows the health in both directions, and the damage plugin is the one
  owner of that rule. The apply of a hit inserts the component at a death. `apply_health_requests`
  inserts it for a set with a health of 0 or less. It removes it for a reset or a set with a health
  above 0. Each of the two apply functions calls one private function after its write of the
  health. `spawn_health` inserts it when the initial health is 0 or less, with the initial death
  time. Today the load computes the rule itself (`persistence.rs:239`).
- The dying test is `Has<Dying>`, for the pass, the AI and the pose.
- Each counter has one function in the rules crate: the decrease of the damage cooldown, the
  decrease of the hurt time, and the advance of the death time. Two systems call them.
  `count_timers` calls the three for an entity that is not a player. `count_player_timers` calls
  the three for a player.
- Each system visits only its part of the work list: the entities with a timer above 0 or with
  `Dying`. The apply of a hit and the apply of a health request add an entity to the part that its
  component `Player` selects. They call one function after the write of the health, which also
  inserts or removes `Dying`. An insert of `HurtTimers` adds an entity with a timer above 0 or with
  a health of 0 or less, through a component hook of the damage crate. The observer
  `track_inserted_vitals` goes.
- `spawn_health` inserts `Dying` only for an initial health of 0 or less, and it removes nothing.
  The load of a save with a health above 0 removes `Dying`, because a load overwrites the health.
- A feed only appends to the end of a part. Each part keeps a head that is sorted and has no
  duplicates across ticks. Where a part is counted, the system sorts only the entries added since
  the last count and merges them into the head. `count_timers` does it for the part of the other
  entities, and `count_player_timers` for the part of the players. No apply sorts the list.
- `count_timers` skips an entity with `MotionHold`. That component of
  `mcrs_minecraft_engine_entity_motion_state` is the one datum for "the replication holds this
  entity" (PHY-ORD-011), and the damage plugin depends on that crate today. A player never has it.
  Today that system has the name `tick_vitals`, and it counts for a held entity. Section "The other
  components of the same domains"
  gives the marker its one source.
- Known limit: `count_timers` skips only an entity with `MotionHold`. It still counts for an entity
  in a section that does not tick entities, which the pass does not step. Commit 11 does not change
  the gate of `count_timers`. The pass advances `Age` after `count_timers`, so a read of `ticked`
  before the pass lags one tick. The limit stays open.
- The owner writes a value only when it differs. So `Changed<Health>` is a real change of the
  health. `send_health` and the health display read it. `publish_pose` and the death screen read
  `Added<Dying>` and the removal. `hide_dead_players` reads `Changed<Dying>`, which
  matches only the players that die.
- The initial values are construction, not a request. `spawn_health` of the damage plugin takes
  the health, the absorption, the hurt time and the death time, and inserts them. Persistence
  passes the values of the save. So a save in the same tick writes the loaded values.
- A health request is a reset (respawn) or a set (the client, from its packets).
  `apply_health_requests` runs before the hits of the packet phase and after `respawn_players` in
  `WorldWrite`. A request is not a hit, and no hit filter sees it. It holds no order tag, because
  each source sends requests in the order of arrival. A stable sort by the target keeps that
  order on one target. Section "Lists that become messages" states how a host cancels a request.

The order of one tick follows the specifications:

1. `apply_health_requests`.
2. The apply of the packet hits (ATK-ORD-002). The target then does its tick with the health after
   the hit (DMG-ORD-001).
3. `count_timers`, after the packet phase and before the AI, in the public set `DamageSet::Count`
   with the freeze gate. It is the base entity tick of an entity that is not a player. It
   decreases the hurt time, then the damage cooldown, and then advances the death time (DMG-ORD-001
   step 1, DMG-HIT-006, DMG-DTH-003). Today it runs after the AI, and also for a player. The AI
   crate puts its set after `DamageSet::Count`.
4. The apply of `WorldWrite`, after the step of each entity (DMG-ORD-001, DMG-ORD-002), and the sync
   point after it. Then `DamageSet::Report`, where the readers of `Damaged` and `Died` run.
5. `count_player_timers`, after `DamageSet::Report`, in the public set `DamageSet::PlayerCount`,
   before `respawn_players`. It is the tick of a player in the tick list of its dimension. It
   decreases the damage cooldown, then the hurt time, and then advances the death time (DMG-PLR-002,
   DMG-DTH-003).
6. The own hits of the server part of a player: the hits of its base entity tick, the block effects
   and the hunger. No source of such a hit exists today. The domain that adds one splits
   `count_player_timers` into its two parts again and applies its hits between them. That is one
   more run of the apply function of the damage plugin, with a report set of its own. The issue of
   that domain states the sets.
7. `apply_health_requests`, for the reset of a respawn.
8. `clamp_health`, in `DamageSet::Clamp`.

The names of the sets can change in review. `count_player_timers` is one system until step 6 has a
source, because no hit lies between the two parts of the tick of a player today.

The damage plugin states each edge of these sets. `DamageSet::Apply`, `DamageSet::Report`
and `DamageSet::PlayerCount` are one chain. A reader in
`DamageSet::Report` thus reads the counters as the hit left them: the death time of a player that
died in this tick is 0 there. `respawn_players` is after `DamageSet::Report` today. Its crate also
puts it after `DamageSet::PlayerCount`.

The systems give the removal ticks of DMG-DTH-003. Let `D` be the tick in which the hit that kills
applies.

| Target | Place of the hit in tick `D` | First count | Removal |
|---|---|---|---|
| not a player | the packet phase, or a command | step 3 of tick `D` | `D + 19` |
| not a player | the apply of `WorldWrite` | step 3 of tick `D + 1` | `D + 20` |
| a player | each place | step 7 of tick `D` | `D + 19` |

- The removal of a body that is not a player is a test of the pass: a body with a death time of 20
  or more does no step, and the pass appends its removal before the kernel runs (PHY-ORD-019 step
  1). Today such a body does one more step. The pass runs after step 3, so the removal is in the
  tick in which the death time reaches 20.
- The pass does not step a player. `hide_dead_players` runs after step 7 in the same tick, and
  removes a player whose death time reached 20 (PLD-DTH-002). The set of step 7 is public, so that
  the crate of that system can name it.
- The seventh text counted for each entity before the AI. A hit of the pass then gave a player the
  removal in `D + 20`.
- DMG-DTH-003 names a third place for an entity that is not a player: a hit in its base entity
  tick, before its death time step. No source of such a hit exists today. The domain that adds one
  applies its hit before the count, in the same system set. This RFD builds no apply point for it.
  Section "Extension points for planned features", note 3, lists the public sets that exist.

**The damage cooldown of a player.** The order of steps 2 to 7 gives the intervals of DMG-PLR-002.
A full hit sets the damage cooldown to 20, and a hit is full when the cooldown is 10 or less.

- A full hit of step 2 or of step 4 in tick `T` lets an own hit of step 6 be full in tick `T + 9`:
  step 5 ran ten times.
- A full own hit of step 6 in tick `T` lets a hit of step 2 or of step 4 be full in tick `T + 11`
  at the earliest: in tick `T + 10`, step 5 ran only nine times before that hit.
- Two full hits of the same step are 10 ticks apart at the least.
- The 9 and the 11 are the game. They follow from the two parts of the tick of a player, so they
  are no deviation (DMG-PLR-002).
- A hit of another entity on a player applies in step 4, before step 5. In the game, such a hit
  reads the cooldown before or after the decrease, by the place of the two entities in the tick
  list. That place is the order in which the entities entered the list. The pass has no such
  order, so the apply step has one fixed place: before the decrease. This is the deviation
  ATK-DEV-007 of `player-attack.md`.

**The frozen game.** CMD-TICK-012 states which entities tick while the tick command freezes the
game: each player, each entity that a player rides, and each passenger of such an entity.

- Two gates exist. `tick_runs_normally` is the freeze gate of the tick command. `GameTickSystems`
  is the gate of the pause of an integrated server; it does not stop for a frozen tick. Each count
  set is inside `GameTickSystems`, so no entity counts in a paused game.
- A player does both parts of its tick in a frozen tick (DMG-PLR-002). So `count_player_timers`
  has no freeze gate. A hit on a player is a full hit again
  after the same ticks, and a player that dies in a frozen game leaves its viewers after 20 ticks
  (PLD-DTH-002). Today the one system counts for a player inside `GameTickSystems`.
- An entity that does not tick keeps its three counters. A mob that dies in a frozen game stays in
  the world with the death time 0 (CMD-TICK-012). So `count_timers`, the AI and the pass have the
  freeze gate.
- The freeze gate is one condition for the whole world. It is exact today, because
  no entity rides another: no crate has a passenger component. The predicate "this entity ticks in
  a frozen game" is then "it is a player", and no player is in `count_timers`, the AI or the pass.
- With the first mount, the gate is wrong for a passenger tree that holds a player. The RFD of the
  mounts replaces the condition with one predicate for each entity, over the mount relation.
  `count_timers`, the AI and the pass call that one predicate. A gate for one of the three alone is
  a defect. This RFD builds no part of it, because it has no relation to read.

The second text of this amendment stored end ticks, so that no system counted down. Section "The
other components of the same domains" compares the two forms again and keeps the count.

**The same test for the other components.** A component is split when a part has another writer, or
when a reader of `Changed` gets changes that it does not need.

- `Gait`, `Body` and `StepOutcome`: the pass writes each field in each step, and no reader uses
  `Changed` on them. No split.
- `TeleportSync`: one state of one protocol, with one owner. No reader uses `Changed` on it. No
  split.
- `AttributeInstances`: its dirty mask is a second kind of data with its own writers. It goes; the
  readers take the `AttributeChanged` messages.
- `MotionState`: commit 11 splits it into the owned components and deletes it.
- `Defence`, `AiBody`, `AiDriver`, `MotionHold`, `MotionKind` and the state of the local player:
  section "The other components of the same domains" has them.

**Rest.** A body is at rest only at a fixed point of each value that the pass writes, the body
turn included. The pass tests in each step, from values that it reads: the input of `Steering`
adds nothing (PHY-INP-002) and its jump input is false, the wanted rotation equals
`Orientation`, and no other wake cause of PHY-SKIP-002 occurs. `apply_body_requests` wakes its
targets. The pass does not write `Steering`, so the decay goes on while the body is at rest, as
in the game. Thus `Rest` changes no value. The stamp `Regrids.stepped` and the pairs of
`bypass_change_detection` and `set_changed` on `MotionState` go. The field
`StepOutcome::stepped_at` and its write through `bypass_change_detection` go too, in commit 16.

**The client.** The client adds the same motion plugin for the entities that it steps
(`simulated_step`), and its receive systems send body requests. A receive system reads the
pending body: `pending_body` applies the requests of the frame that wait to the stored body, and
the resource `PendingBodies` of the motion crate keeps that result until the apply. `OrbTarget`
holds only the target position and the step count of the last position packet. `OrbTurn` holds
the target rotation and its own step count. The receive system writes both once for each packet.
`step_orb_targets` moves the body one step to the target in each tick, so no request is made for
each orb in each tick. The pass of the client gives the kernel the visual `Age` minus a lag: 1,
or 2 for an experience orb. Commit 16 drops the extra lag of the orb together with
`hold_entities_that_do_not_step`. Today an orb of the client has two ages: `step_orb_interpolations` reads the `Age` of
`mcrs_minecraft_entity_visual` beside the age in `MotionState`. After step 3 the type is one: `Age`
of `mcrs_minecraft_motion_state`, a component under the `bevy` feature, and the type of the visual
crate goes. The render crate `mcrs_minecraft_entity_view` and the rules crate
`mcrs_minecraft_entity_visual_frame` query `Age` today, and neither can name a type of layer 5.

```rust
pub struct Age(u32);

impl Age {
    pub fn new(ticks: u32) -> Self;
    pub fn get(self) -> u32;
    pub fn advance(&mut self);
}
```

- The field is private. A write is `advance()`, which adds 1 and saturates at the maximum. The
  pass of today wraps.
- `Age::new` is for a spawner: a new entity, a loaded entity, and a recorded scene
  (`scene_record.rs:202` of `mcrs_minecraft_client_scene_capture`). No system calls it for an
  entity that has an `Age`.
- Six crates name the `Age` of the visual crate today with no dependency on
  `mcrs_minecraft_motion_state`, and each takes that dependency in commit 11:
  `mcrs_minecraft_entity_visual`, `mcrs_minecraft_entity_visual_frame`,
  `mcrs_minecraft_entity_view`, `mcrs_minecraft_client_entity_view`,
  `mcrs_minecraft_client_scene_capture` and `mcrs_minecraft_engine_entity_visual`.
  `mcrs_minecraft_client_entity` has the dependency today. The crate is in layer 4, and its
  dependency on `bevy_ecs` is optional.

`Age` has one owner on each side, and one world has only one side.

- On the server, the pass is the one writer. It calls `advance()` in each step.
- On the client, `tick_entities` of the visual tick plugin is the one writer. The pass of the client
  never writes it.
- The motion crate has one system of the pass for each side, and the plugin adds the one of its
  side. Both call one private step function. That function takes the key, the entity type and the
  age as values, as `Moving` shows.
- The system of the server takes `&EntityUuid`, `&EntityType` and `&mut Age`. The system of the
  client takes `&ClientEntity`, which holds the key and the type of a client entity
  (`client_entity.rs:12`), and `Ref<Age>`. So the motion crate depends on
  `mcrs_minecraft_entity_visual` from commit 11, for `ClientEntity`.
- That edge is accepted for a limited time. It keeps the layers:
  `mcrs_minecraft_entity_visual` is in layer 4, below the motion crate. No crate of the server
  depends on it today, so a server then builds the visual model of the client. The added build is
  that one crate: its item crates are dependencies of the server today.
- The edge ends with a follow-up issue, "client entity ids", which is to be opened: no open issue
  owns it today. #1321 is the nearest one, and it does not list the two fields. That issue gives a
  client entity the components `EntityUuid` and `EntityType`, and deletes `ClientEntity::uuid` and
  `ClientEntity::kind` in the same change. The pass then has one system for both sides, and the
  motion crate loses the edge. Until then a client entity gets neither component, so the client
  holds no second copy of its key or of its type.
- The edge to `mcrs_minecraft_engine_tick` keeps the layers too: that crate is in layer 5 and
  depends only on `bevy_ecs`.
- So no system of the client outside the visual tick has mutable access to `Age`, and the check
  `component-owner` can hold the rule.

**The step test.** One function gives the fact "this body did a step in this tick", on both sides:
`ticked` of `mcrs_minecraft_engine_entity_motion_state`, over `Age` of `mcrs_minecraft_motion_state`.

```rust
pub fn ticked(age: &Ref<Age>) -> bool;
```

- Today the fact has two tests. `StepOutcome::is_of` compares the stamp `stepped_at` with the tick.
  `ticked` of `mcrs_minecraft_engine_entity_visual` (`tick.rs:20`) reads the change tick of `Age`.
  A render crate cannot name `StepOutcome`, so the stamp cannot be the one test. That argument
  holds for `Age`: a render crate reads `Age` and calls no `ticked`.
- The change has two commits. Commit 11 moves `ticked` to
  `mcrs_minecraft_engine_entity_motion_state`, with the body of today, and deletes it from the
  visual tick crate. Its four callers of today import it from the new home.
  That is a move, and commit 11 stays a `refactor`.
- Commit 16 does the rest, and it is a `fix`. It gives `ticked` the two conditions below. Each
  reader of `is_of` reads `ticked`. It deletes `stepped_at` and `is_of`. Only that commit gives
  the pass of the client the runs of `tick_entities`, so no reader of the client can leave the
  stamp before it.
- So the motion crate takes no dependency on `mcrs_minecraft_engine_entity_visual`. The eleventh
  text added that edge in commit 16.
- The function is true when two conditions hold. A write of `Age` is newer than the last run of
  the system that reads it. The private bit `stepped` of `Age` is set: `Age::advance` sets it, and
  `Age::new` clears it.
- A change tick cannot tell an insert from a step. The insert of a command stamps the change tick
  as a write does. So the second condition reads the bit and no change tick.
- Today the second condition is "the value is above 0". That is wrong for an entity that a
  spawner inserts with an `Age` above 0: a loaded body, or an entity of a recorded scene. The
  insert makes the component changed, and the value is above 0, so the test of today is true in
  the spawn tick with no step. With the bit, an insert is never a step. A body that the pass steps
  in its spawn tick gives true, because the pass calls `Age::advance`.
- `ticked` is a function of a crate of layer 5, so the `bevy` feature of
  `mcrs_minecraft_motion_state` adds only derives. A render crate reads `Age` and does not call
  `ticked`.
- On the server, the readers are `decide_falls` and `step_items`. On the client, they are the
  pass, `step_orb_targets`, `burn_fuses`, `remove_spent_entities`, `step_orb_turns`,
  `tracked_velocity.rs` and `entities.rs` of the entity view.
- The test is right only for a reader that runs after the writer of `Age`, in each run of the
  schedule in which that writer runs. A reader that a run condition skips takes the write of that
  run for a new write in a later run.
- `decide_falls` and `step_items` meet the rule: each has a condition that is true while a body of
  its kind exists.
- `publish_motion` does not read `ticked`, and it keeps its run condition `has_motion_work`. It
  publishes only the bodies in `Movers`. The pass puts a body in `Movers` when its step bounces, so
  `publish_motion` reads the bounce from `StepOutcome::kernel` of each mover (question 25).
- A reader can run more often than the writer. In a frozen tick the pass does not run, and a
  reader that runs then gets false.
- On the client, the pass does not step an experience orb whose `Age` is 1, and `ticked` is true
  for it. `remove_spent_entities` is the one reader that sees such an orb. It then reads the first
  `StepOutcome` of `spawn_body`: the start is the position of the body, and the result is the
  default. So it tests the position of the orb.
- The client needs two more facts of the schedule. `tick_entities` runs before the pass in the same
  schedule. The pass runs in exactly the runs of that schedule in which `tick_entities` runs.
- The second fact is false today. `tick_entities` has the run condition `run_world_ticks`. The pass
  has two `resource_exists` conditions, for `ColumnStore` and `ClientPhysicsTables`, and not that
  one. A pass that a condition skips takes the write of that run for a new write in a later run, in
  which the world does not tick.
- Commit 16 gives both systems the same runs. `run_world_ticks` moves to one system set that holds
  `tick_entities` and the pass. The two `resource_exists` conditions go: the block source of the
  client takes each resource as an `Option`, and `lend` gives `None` without one. The pass then
  returns early, as `tick_entities` does for its area. A system that returns early has run, so its
  last run advances.
- A write of `Age` by a second system makes the test true for a body that did not tick. That is
  the reason for the one writer on each side.

A player is a body with its own components. The pass does not step a player. The rebuild reads
the player components and writes a player row. The server does not push a player: the pass
queues a push only for a mob, and a player row exists so that the player pushes mobs. One
position component for every entity is its own change, step 6 of the migration.

### The dying state and `NoGravity`

The maintainer ruled on two questions of `docs/spec/entity-physics.md`. The specification states
both rulings now, and the two questions are closed there.

- **The flag, as the game (PHY-ATT-002).** `NoGravity` is one flag. A command, the save and the
  flying move control set it, and the last request wins. A `parrot` from a summon with `NoGravity`
  true falls after its first step that is not a move. A save and `/data get` show the value of the
  game.
- **The dying state, a deviation (PHY-DEV-016): each dead body falls.** A living body in the dying
  state does the travel step of a walker, with the gravity of its attribute and with no input. It
  does not read `NoGravity`, `Travel` or `Steering`, and it does not use the travel step of the
  flier category. The flag and the gate keep their values for the save.

The rule has no exception. A dead `bee`, `parrot` or `wither` falls, and so does a dead `allay`,
`ghast`, `phantom` or `happy_ghast`, a dead mob with `NoAI`, and a dead mob that a command gave
`NoGravity`. In the game the first three float and drift with their last vertical input for 20
ticks, and the others do not fall (PHY-ORD-016, PHY-ORD-019).

The rule costs one test of the dying state in the kernel, where the gravity and the travel step
are selected. It needs no field and no rule for the save.

### Attributes and effects

This section is a proposal of the author.

A mob and a player read a movement attribute by the same rule: the value of the instance at the
time of the read, with no cache (PHY-ATT-001). So the model is one: the attribute instances are
the truth, and `MotionAttributes` is the value that a kernel takes.

```rust
impl MotionAttributes {
    pub fn of(instances: &AttributeInstances) -> Self;
}
```

- The component is one: `Attributes` of the attribute plugin, which holds `AttributeInstances`
  of `mcrs_minecraft_entity_attribute`. The text below names the value. A player has
  it on both sides, and a mob has it on the client. On the server a mob has `MobAttributes`,
  which is the same instances without the bases. Step 3 gives a server mob `AttributeInstances`
  and deletes `MobAttributes`, with the second branch of `apply_attribute_edits`. 13 files name
  `MobAttributes`. The cost is about 40 bytes for each mob. The pass then reads a type of layer 4,
  and the bases come with the component.
- `MotionAttributes` stays a plain `Copy` value of `mcrs_minecraft_motion_state`. `travel`,
  `tick_entity`, `tick_player` and the prediction log already take it.
- The pass calls `MotionAttributes::of` for each living body that it steps. The value lives on the
  stack of that step. No attribute writer runs inside the pass, so one read for one step equals a
  read at each use. The modifier of the frozen ticks of a later domain changes after the pass,
  and it acts in the next tick (PHY-ATT-003).
- A living body with no `AttributeInstances` reads the attribute defaults. No spawner of this
  workspace makes one. Spawn gives each mob the component with the bases of its type (ATR-BASE-003),
  so no mob reads a default in place of a base. 19 types have another base of `step_height`, and 7
  types have another base of `jump_strength`. `MotionRow::step_height` goes for a living type.
- The player kernel takes the same value. `movement_speed` and `sneaking_speed` have no reader in
  the mob kernel: the AI reads the first, and only a player has the second. In commit 10 they leave
  `MotionAttributes` and become fields of `PlayerState`, beside `sprint_speed`. Step 3b moves the
  three speeds to `PlayerStats`. So the function builds only what each kernel reads: `gravity`,
  `step_height`, `jump_strength`, `scale`, `movement_efficiency`, `bounciness`, `friction_modifier`
  and `air_drag_modifier`.
- The prediction log follows in the same commit. `Change::Attributes` of
  `mcrs_minecraft_move_predict` holds a `MotionAttributes` and the sprint speed today, and
  `tick_player` reads the two other speeds from that `MotionAttributes`. From commit 10 the change
  holds the `MotionAttributes` and the three speeds. Without this, a replay keeps the walking speed
  and the sneaking speed of the first candidate. Commit 10 thus changes a public type of a rules
  crate and is a `fix`. It adds a test: a replay over a change of `movement_speed` and of
  `sneaking_speed`.
- On the client, `write_motion_inputs` writes these values into `LocalMotion` until step 3b. In step
  3 it calls the same function when an `AttributeChanged` message of the local player arrives, and
  the function replaces `motion_attributes` of `mcrs_minecraft_client_player`. Step 3b deletes the
  system and the stored values: the local step calls the function in each tick, as the pass does
  for a mob.
- The AI reads `step_height`, `movement_speed` and `flying_speed` from `AttributeInstances` at its
  own step, not from a copy. The rebuild reads `scale` the same way, for each living body.
- A field has a reader in the kernel. `flying_speed`, `safe_fall_distance` and
  `fall_damage_multiplier` come with their first reader.

The cost is not measured. One call is 8 reads of a value. Each read is a mask test, a linear
find in the static slice of the type, and a find in the sorted instances of the entity. An
instance with modifiers is folded in three passes over its modifiers, one for each operation. A
mob with no modifier touches no heap. There is no `HashMap` and no string. The rebuild adds one
read of `scale` for each living body.

The measurement comes first. The bench scenes put their modifiers on `gravity`, `scale` and
`step_height`, which the mob kernel reads. A modifier of `movement_speed` costs the pass nothing.
The pull request states the tick with and without modifiers. If the tick misses the budget, the
result goes to the maintainer with the numbers. This RFD does not choose a cache before that.

Options not chosen:

- **A copy in a component** (`Living.attributes` with `project_motion`). It is a materialized
  projection with a second owner, and it was the source of the wrong bases.
- **The kernel borrows the instances.** The player kernel cannot use it, because the prediction
  log needs a value. So mobs and players would have two kernel inputs for one rule.
- **`MobAttributes` stays, and the pass takes the bases from the entity type.** The pass then
  depends on the mob crates for a read, and a host learns two components for one fact.
- **A read trait with two hosts.** It adds a generic parameter to each kernel function, where
  people build. One value type gives the same result.

The effects follow the same rule. The set of active effects of an entity (EFX-INS-001 of
`status-effects.md`) is the truth. No crate has it yet. `MotionEffects` is the value that the
kernel takes: `slow_falling`, `levitation`, `jump_boost`, `weaving` and `blindness`.

- The pass passes `MotionEffects::default()` for a mob until the effect domain exists. Then the
  pass computes the value from the active effects of the entity at each step, as it does for the
  attributes. No `MotionEffects` component exists on a mob.
- `speed`, `slowness` and the frozen ticks are modifiers of `movement_speed` (EFX-ATT-002). They
  are not fields of `MotionEffects`.
- From step 3b the local step of the client passes `MotionEffects` in `PlayerStats`, as it does for
  the attributes. Until then `LocalMotion` holds the value.
- The system set `MotionEffects` of `engine_entity_motion_state` is not this value. Step 5 gives
  the set another name, when the drain replaces its systems.

Options not chosen: a field of `Gait`, which gives the component a second writer; a part of
`MotionAttributes`, which mixes two sources with different packets; a `MotionEffects` component,
which is `project_motion` again.

### The other components of the same domains

This section is a proposal of the author. A read of the code at `origin/main`, commit
`a8989180b1`, found more components of these domains with a bundle, a copy or a second writer.
Each one gets the rule of section "Components and owners". This section states the owner, the
shape, and the commit or the step that deletes the old path.

**Defects of today.** Each row is behaviour that is wrong at that commit.

| Defect of today | Fixed by | Where |
|---|---|---|
| No code inserts `Velocity` on a server player, so the knockback of a player reads zero | the server stores no velocity of a player, and the push starts from zero by design | "A player", commit 7 |
| The armor of a player is ignored: only a mob gets a `Defence` from its attributes | the apply builds `Defence` at each hit, for each entity | commit 14 |
| The refresh of `Defence` builds a new value and loses both invulnerability flags | no stored `Defence`; the gate reads the game mode at each hit | commit 14 |
| The health stays above a max health that became lower, and two functions compute the max health | one function, and `clamp_health` | commit 14 |
| The sprint modifier and the creative ranges change the instances with no `AttributeChanged` | only `apply_attribute_edits` can write `Attributes` | commit 9 |
| On the client, the slow of an attacker changes the velocity in `LocalMotion` only, and a login sets `LocalMotion` to zero but not `Velocity` | the local player has one velocity, in `Body` | step 3b |
| The spawn of a mob is announced to the tile of the current position, with the state of a snapshot | no snapshot; the announce reads the components | commit 16 |
| The AI takes the tick before its step as the tick of a hit, which is wrong after a step that a gate skipped | the AI reads the tick of the hit record | commit 15 |
| The immunity of a mob is computed once, when the mob is added; a mob from before the registries has none | a table by entity type, read at the hit through the component `EntityType` | commit 14 |
| The preview of `/damage` reads a stored `Defence`, so it has the three defects above | the preview calls the builder that the apply calls | commit 14 |

**`Defence`.** Today `Defence` is one component with four kinds of data, and systems of two
crates write it. Commit 14 splits it into two plain `Copy` values of `mcrs_minecraft_damage` with
no `Component` derive. `HitGate` holds what can reject a hit: the immunity and the two
invulnerability flags. `Defence` keeps what lowers an accepted hit: the armor, the toughness and
the resistance. The names can change in review.

| Part | Value | Truth | Read |
|---|---|---|---|
| immunity | `HitGate` | the entity type: the tag `fall_damage_immune` and the fire-immune property (DMG-ATT-003) | a dense table by entity type id, a resource of the damage plugin. One system builds it when the registries change |
| the invulnerability of a player by game mode | `HitGate` | `PlayerGameMode` of the player | at the hit, through one function of `mcrs_minecraft_game_mode`. No copy is stored |
| the invulnerability flag of the entity | `HitGate` | none yet: no code sets it | the builder gives `false` |
| armor, toughness | `Defence` | `Attributes` of the entity | for an accepted hit, for a player and for a mob (DMG-RED-001) |
| resistance | `Defence` | the active effects | `None` until the effect domain exists; then for an accepted hit |

**The entity type.** The table needs the type of the target, and no component below the damage crate
holds it. `Mob::kind` is in `mcrs_minecraft_engine_mob`, which depends on the damage crate.

- The component is `EntityType` of `mcrs_minecraft_entity_type_key`, a crate of layer 4. A new
  `bevy` feature of that crate derives `Component` on it.
- `static_registry!` makes the enum, and it takes no attribute today. It and `static_registry_core!`
  get a list of attributes before `enum`, `$(#[$attribute:meta])*`, and put the list on the enum.
  The keys generator writes the `cfg_attr` line with the derive for this one registry.
- The spawner inserts the component, and no system writes it after the spawn. `spawn_mob_entities`
  sets it for a mob. A player gets `EntityType::Player` as a required component of `Player`, so
  `mcrs_minecraft_engine_entity` takes a dependency on the key crate.
- `Mob::kind` holds the same fact as a reference to the type data. `Mob::uuid` holds the key of the
  mob, and `MotionState` holds it a second time. No body of the server has the component
  `EntityUuid` today.
- Commit 11 deletes `MotionState`, so each spawner of a body on the server inserts `EntityUuid`
  from that commit: `spawn_mob_entities`, `begin_falls` and `spawn_motions`. From commit 11b each
  of them calls `spawn_server_body`, which inserts `EntityUuid` and `EntityType` and then calls
  `spawn_body`. `spawn_mob_entities` inserts `Mob` after that call, so the observer on the add of
  `Mob` finds both. `spawn_body` takes no key and inserts no `EntityUuid`. It inserts no `Age`
  either: `Body` requires `Age`, with `Age::new(0)`.
- The hold of the replication does not depend on the order of the inserts. It holds a body that
  has no `MotionId`, and it ends the hold when the `MotionId` comes. So a spawner can insert the
  `MotionId` before or after `spawn_body`.
- On the client, the key of an entity is `ClientEntity::uuid`. The pass reads the key by side, as it
  reads the type (see "The client"). The query of the pass of the server asks for `EntityUuid`, so
  a body with no key is not a body of the pass. No spawner of this workspace makes one, because
  each spawner of the server calls `spawn_server_body` (question 29).
- The phase of a body is `EntityUuid::phase_offset`. No component holds it. The pass and the
  full evaluation of the AI compute it from the key.
- Until commit 11, the push function of the hit list reads the key of a target from `MotionState`
  for a body and from `EntityUuid` for a player, as the damage apply does today.
- Commit 11b deletes both fields of `Mob`. It is a `refactor` commit of its own, before the body
  turn and before commit 14. `Mob` keeps `looks`, `custom_name` and `tags`.
- A reader takes the type data with `EntityTypeData::of`, which gives `None` for a type with no row.
  The policy is one: no entity is admitted as a mob without type data. The spawn request already
  holds the type data, so its source refuses such a type, and `spawn_mob_entities` inserts the type
  of that data. So each entity with `Mob` has a row. A reader that gets `None` skips the entity and
  does not panic.
- The readers of `Mob::kind` are `set.rs:102`, `attack_packet.rs:124`, `knock_back.rs:166`,
  `describe_player_deaths.rs:82`, `mob_ai_plugin.rs:166` and `:169`, `apply_attribute_edits.rs:52`,
  `mob_defence.rs:31` and `:53`, and `publish_motion.rs:197`. The last one fills the row of the
  replication codec that `mob_trackers.rs:196` reads.
- The readers of `Mob::uuid` are `mob_index.rs:32` and `:43`, and the same row of the codec for
  `mob_trackers.rs:220`. Each reads the field until commit 11b, and `EntityUuid` from commit 11b.
- The constructors are `mob_spawn.rs:104` and three in the test `engine_determinism.rs` of
  `mcrs_minecraft_vanilla_mob_ai`.
- A body with no `EntityType` has no row in a table by type. The gate then has no immunity.
- `ClientEntity::kind` holds the same fact on the client. No client code reads the immunity table.
  The move of the client to the one component belongs to the follow-up issue "client entity ids"
  (see "The client").

**The motion row.** Today each body holds `MotionKind`, a copy of a `MotionRow`. Computed from its
fields, a row is about 60 bytes. The row is a function of the entity type: `mob_row` computes it
from the type data, and an item, a falling block, a primed TNT and an experience orb take a fixed
row. So the component is a stored projection of `EntityType`, and no measurement asks for it.

- Commit 14 deletes `MotionKind`. The row comes from one function of the motion crate, from the
  entity type to the row. It gives no row for the type of a player. It replaces `mob_row` of
  `mcrs_minecraft_engine_physics` and the `match` of `receive.rs:420` to `:428` of the client. The
  motion crate takes a dependency on `mcrs_minecraft_entity`, for the type data, and on
  `mcrs_minecraft_entity_type_key`.
- The function gives a mob a row on both sides. The `match` of the client gives a row only for the
  four types that the client steps, and so a mob of the client gets no body. That gate stays, as
  its own function of `mcrs_minecraft_client_entity`: "the client steps this type". The receive
  system calls `spawn_body` only for such a type. The row function is not that gate.
- The function builds the row at each step, with no table: one `match` and one value on the stack.
  `Moving::kind` borrows that value.
- On the server, the system of the pass reads the component `EntityType`, and each spawner of a body
  inserts it: a mob, an item and a falling block. On the client, the system of the pass reads
  `ClientEntity::kind`, which holds the type today. A client entity gets no `EntityType` component
  in this RFD, so the client has no second copy. The type is a column of the query of each side,
  as the key and `Age` are.
- The row has no field that differs by side, and the function takes no side. Today the item
  spawner of the server sets `lifetime` to `None`, and the item of the client keeps the lifetime of
  the row. That is one of the two ages of an item (see "Out of scope"). Only the expiry test of the
  pass reads the field, and the pass takes the side. Until the issue of the two ages closes, that
  test does not apply the lifetime to an item on the server, as today. The kernel does not read
  the field. This is a choice of the author for the maintainer to see.
- The pass steps each body whose type has a row and that has no `PlayerGait`. A body with
  no entity type, or with a type that has no row, is not a body of the pass. No spawner of this
  workspace makes one. A host that needs a row of its own reopens this with its use.
- The bench of commit 14 compares the function with the stored row. A loss above the noise goes to
  the maintainer with the numbers. A stored row then needs the cost model that the skill `bevy-ecs`
  asks for.

**One builder, in two stages.** The damage plugin has one public system parameter, `Defences`.
The apply of the hits and the preview of `/damage` both use it. No other code builds a `HitGate`
or a `Defence`. The code below is an outline.

```rust
impl Defences<'_, '_> {
    pub fn gate(&self, target: Entity) -> HitGate;
    pub fn defence(&self, target: Entity) -> Defence;
}

pub fn hurt(
    health: &mut HealthState,
    timers: &mut HurtTimersState,
    gate: HitGate,
    defence: impl FnOnce() -> Defence,
    types: &DamageTypeRules,
    hit: Hit,
) -> HitResult;
```

- `hurt` is a function of the rules crate, so it takes the values and no component. Today it takes
  `&mut Vitals`, `&mut HitRecord`, `&Defence`, the rules, the hit and the tick (`hurt.rs:12` to
  `:19`). The outline splits `Vitals` into the health and the timers, and replaces `&Defence` with
  the gate and the closure. The record and the tick leave the kernel. `hurt` returns `HitResult`,
  which tells if the hit passed the gate. The apply updates the record from it, calls `hurt` on a
  copy of the values and writes each component with `set_if_neq`, as it does today.
- The kernel `hurt` tests the life, the two flags, the immunity and the cooldown first. It calls
  `defence` only for a hit that passes each test. `preview` has the same two parameters.
- So a rejected hit costs one table row and one read of the game mode. It reads no attribute.
- Hits are not sparse in each scene. In the scene "Pens" each mob of a full pen takes a crowd hit
  in each tick, and the cooldown can reject many of them. The two stages keep the attribute reads in
  proportion to the accepted hits.
- The pens scene with commit 14 is a pass criterion (criterion 5 of section "Bench and pass
  criteria").
- The values are derived, not materialized. A stored `Defence` needs a refresh on each attribute
  change, on each change of the registries and on each spawn. The three defects of `Defence` are
  these three paths.
- The invulnerability by game mode has no component of its own. The three tables from a game mode to
  it become the one function. The owner of the game mode is not a part of this RFD.
- The gate of a player reads only `PlayerGameMode`. It does not read `Abilities::invulnerable`,
  which the owner of the game mode makes from the same mode. No server code reads that field for a
  hit today, and none does after commit 14. So `mcrs_minecraft_engine_damage` takes a dependency on
  `mcrs_minecraft_game_mode`.
- The component `Invulnerable` of the sixth text is deferred. It has no source: no save of an
  entity and no command sets the flag. It comes with its first source, as a kind of a body request
  does. The field `Invulnerable` of the player file stays a value of the file: the load keeps it,
  and the save writes the same value back. No system reads it as live truth, and the load sends no
  request for it.
- `/damage` is in `mcrs_minecraft_vanilla_command`. Its query of `Option<&Defence>` goes, and it
  calls `Defences`. Its hit goes through the push function of the hit list, as each other hit does
  (section "The write queue"). Today the command counts the sequence itself. The command only
  pushes. The run of `CommandSettle` after the command applies the hit, before the next command
  runs. Today the hit waits for the run of the packet phase, which is the defect of
  determination 11.
- Commit 14 deletes `refresh_defence`, the observer on the add of a mob, `current_defence`,
  the default `Defence` of a player and the `Component` derive.
- The damage plugin then reads `Attributes`, so `mcrs_minecraft_engine_damage` depends on
  `mcrs_minecraft_engine_mob_attributes`. Today that crate depends on `mcrs_minecraft_engine_mob`,
  which depends on the damage crate. Its uses of the mob crate are four, and each goes. The filter
  `Mob` and the required component `MobAttributes` go in commit 9, where `apply_attribute_edits`
  serves each entity with `Attributes`. `Mob::kind` goes in commit 11b. The required component
  `Defence`, with `mob_defence.rs`, goes in commit 14. The edge to `MobPublish` goes in commit 9.
  So commit 14 removes the dependency, and no fallback is necessary.
- Each edge of the order is in the crate of the consumer, from commit 9. `AttributeEdits` names no
  other set.
  - `mcrs_minecraft_engine_entity_motion_replication` puts `MobPublish` after `AttributeEdits`: its
    system `publish_mob_attributes` reads the message. From commit 14 it also puts `MobPublish`
    after `DamageSet::Clamp`, because the view of a mob holds its health (`publish_motion.rs:250`).
  - `mcrs_minecraft_engine_player` puts `OwnAttributesSet` after `AttributeEdits`. It holds the
    one member of the set, `send_own_attributes`, which reads the message.
  - The damage plugin puts `DamageSet::Clamp` after `AttributeEdits`.
  - `mcrs_minecraft_vanilla_attributes` puts `AttributeSources` before `AttributeEdits`. Its edge
    of today, `AttributeSources.before(OwnAttributesSet)`, goes: it follows from the two edges
    above.
  - `mcrs_minecraft_engine_player_death` keeps `send_health.after(OwnAttributesSet)`.
- `OwnAttributesSet` stays in `mcrs_minecraft_engine_player_state`. The replication crate keeps its
  edge `OwnAttributesSet.before(MobPublish)` (`entity_motion_replication_plugin.rs:58`). Both sets
  append to `TileEvents`, and the edge fixes the order of their events. The replication crate
  depends on the player state crate today, so the edge needs no new dependency. A host of layer 5
  that adds the replication plugin thus gets the order with it.
- The ninth text moved the set to `mcrs_minecraft_engine_player` and the edge to the plugin group
  `mcrs_minecraft_server`. A host of layer 5 without that group then lost the order. The other
  option, a dependency of the replication crate on `mcrs_minecraft_engine_player`, adds one
  dependency for one set name.
- The cycle of the eighth text came from the edge of the attribute crate, not from the home of the
  set. Until commit 9, the attribute crate depends on the player state crate. From commit 5, the
  player state crate reads the health components of the damage crate. From commit 14, the damage
  crate depends
  on the attribute crate. Commit 9 removes the first edge, so no cycle exists at commit 14.

**The max health.** One function gives it: `max_health(&AttributeInstances) -> f32` of
`mcrs_minecraft_damage`. That crate then depends on `mcrs_minecraft_entity_attribute`, a crate of
the same layer.

- `spawn_health` takes the instances and starts the health at that value (DMG-ATT-001). A mob
  with a modifier of `max_health` at its spawn then starts with the modified value.
- A player gets the value from `player_max_health` of `mcrs_minecraft_engine_damage`. It calls
  `max_health` when the player has `Attributes`. Only `MobAttributesPlugin` inserts `Attributes`,
  so for a player without them the function uses the base of the player type.
  The spawn of a player, the load of its saved health and the respawn call it.
- Each hit, heal and health request passes the value to the kernel, which clamps the health to it.
- `clamp_health` is a system of the damage plugin. It reads the `AttributeChanged` messages. For
  each entity whose `max_health` changed, it lowers the health to the new value (DMG-ATT-001). It
  has the run condition `on_message`. So its work is one entry for each change, not a visit of
  each entity.
- `clamp_health` runs only on the server. The client takes the health from the packets of the
  server. So the request part of the damage plugin on the client does not add the system.
- `clamp_health` is in a new public set, `DamageSet::Clamp`. The damage plugin puts the set after
  `AttributeEdits`. `send_health` of `mcrs_minecraft_engine_player_death` runs after the set. So
  the packet of a tick has the health after the clamp. The damage crate cannot name `send_health`,
  which is in a crate above it.
- Commit 14 deletes `max_health` of `mcrs_minecraft_engine_player_flow` and `mob_health` of
  `mcrs_minecraft_engine_physics` (`mob_vitals` before commit 5).

**The attribute signal.** The signal is one: the message `AttributeChanged`. The dirty mask goes
in commit 9.

- `apply_attribute_edits` sends one message for each instance that it changed. The write of
  `Attributes` is `pub(crate)`, so no writer can change an instance without the message.
- The readers of the message are `send_own_attributes`, `publish_mob_attributes` and `clamp_health`.
  `write_motion_inputs` of the client reads it until step 3b deletes that system.
- Three run conditions of the interface read `Changed<AttributeInstances>` today: the crosshair
  and the health display of `mcrs_minecraft_gui_hud`, and the draw gate of
  `mcrs_minecraft_gui_slots`. They read `Changed<Attributes>` after commit 9. The owner writes the
  component only when an instance differs, so the change is real. Commit 9 thus changes two GUI
  crates, and the pull request needs a run of the client.
- An `AttributeEdit` has six kinds. Four exist: put a modifier, remove a modifier, set a base and
  replace an instance. Two are new: clear each modifier of the entity, and reset each instance to
  the base of the type. The new kinds serve the respawn and the login of the local player.
- The reset acts on a player that has `Attributes`. The join gives them through
  `spawn_attributes`. The implementer checks that the join comes before the login packet acts.
- The constructor of `Attributes` is `pub(crate)`. So each first value comes from
  `spawn_attributes` or from the required component of `Player`, and the attribute plugin
  registers that required component. `PlayerAttributesPlugin` of `mcrs_minecraft_engine_player`
  goes. The attribute crate takes a dependency on `mcrs_minecraft_engine_entity`, which holds
  `Player`.
- `spawn_attributes` sends no message. A reader that needs the first value reads it at the spawn.
- A message, not a mask: the mask is a second kind of data in the component, and the one reader
  that takes it clears it for each other reader. Each reader of a message has its own cursor.

**The times of `HurtTimers`.** The author compared a count with an end tick, the form of
`AttackCounter::reset_at`, and keeps the count. Two facts decide it:

- **The save keeps counts** (DMG-HIT-006). With an end tick, each load and each save converts
  between a count and a tick of the clock.
- **A body that does not tick does not count.** The counts of a held body stop (PHY-ORD-011),
  and the clock of the game goes on. With an end tick, each release of a hold adds the length of
  the hold to each end tick. That is one more writer, with its own order.

The cost of the count is one write of `HurtTimers` in each tick, for each entity of the work list.
No reader uses `Changed` on `HurtTimers`, and the split keeps these writes away from the readers
of `Health`.

The work list is a materialized set, as the list of awake bodies is, which section "Bodies at
rest" rejects. Three differences make this one acceptable:

- It has three feeds, and all are in the owner crate: the apply of a hit, the apply of a health
  request and `spawn_health`. Each mutator of `HurtTimers` and of `Dying` is `pub(crate)`, so no code outside the crate
  can start a
  timer and miss the list. The list of awake bodies has five feeds in several crates.
- An entity leaves the list by a test of its own values: each timer is 0 and it has no `Dying`.
- A missed feed stops a count of at most 20 ticks. It does not stop a body for ever.

`AttackCounter` is different, and it stays. Its reader needs the time since the reset as a value
at each attack, and nothing holds a player.

**The state of the AI.** Today `AiBody` holds type data, the state of the controls, values that
the pass gives back, a counter and copies of the hit record. Commit 15 replaces it with one
component that is private to `mcrs_minecraft_engine_mob_ai`. The name `AiMemory` can change in
review.

| Field of `AiBody` | After commit 15 |
|---|---|
| `kind`, `rules` | go. The AI reads the entity type from the component `EntityType`, and the rules from the AI component of the mob, which gives them to `AiBody` today |
| `control`, `panic`, `idle_time` | fields of `AiMemory`. `MobControl` holds no `BodyRotation` after commit 12 and no `LookDefaults` after commit 15 |
| `travelled`, `turned` | go in commit 12: the pass does the body turn |
| `last_hit`, `strikes`, `hit_tick` | one field: the `HitRecord` that the last step saw |

- `HitRecord` of the damage plugin is the truth of the last hit and holds its tick. The AI
  compares it with the value that its last step saw. So the AI gets the hit and its real tick,
  also after a step that a gate skipped.
- The hit record and the AI read the same clock: `GameTime`, as a `u64`. A writer of a hit in the
  tick stamps it with `time_in_tick`, the current game time. A writer of a hit of a packet or of a
  command stamps it with `time_before_tick`: the game time minus 1, or the current game time when
  the tick does not run normally.
- `AiMemory` is a previous value that its one consumer keeps. No other crate can name it, and no
  reader uses `Changed` on it. `think_mobs` visits each mob with an AI in each tick, so a write in
  each visit costs no visit and wakes no reader.
- The flag "in panic" of the view of a mob is computed from the field at each step.
- Today the idle test reads each player for each mob. From step 7 it reads the player rows of
  `BodyGrid` near the mob.
- `MobControl::new` takes `LookDefaults`, which `AiBody::new` builds from the type data. So each mob
  stores a copy of two values of its type. Commit 15 deletes the field. The look control already
  takes the defaults as a parameter, and `think_mobs` reads them from the entity type at each step.
- The panic state has one field, in `AiMemory`. Each other value of it is computed from that
  field at its read. The fact "no AI" is `Travel`, and the AI keeps no second flag. Commit 15
  deletes each copy of the two facts in the AI crates.

**`AiDriver`.** It keeps one field: the function that gives the AI of an entity type. Its copy of
the world seed goes, and `think_mobs` reads the resource `WorldSeed` of the dimension world. Its
stamp of the last game time is a guard: `think_mobs` reports an error when the game time did not
advance. The stamp moves to a `Local` of `think_mobs`. So the resource does not change in a
steady tick. Commit 15 has both.

**Lists that become messages.** A fact or a request that systems send is a Bevy `Message`, when
the list needs nothing that a message cannot give.

| List of today | After | Commit |
|---|---|---|
| `MobChanges`: the spawns with a copy of the state and of the vitals; the swings | the messages `MobSpawned` and `MobSwung` of `mcrs_minecraft_engine_mob`. `MobSpawned` holds only the entity. The announce reads the position, the state and the health from the components, so the tile and the state are of one time | 16 |
| `EntityWrites` | the message `BodyRequest` of `mcrs_minecraft_engine_entity_motion_state`, with an order tag | 8 |
| the health requests, the player requests | one message type of each owner crate | 5, 7 |
| `MobIntent` | none: `Steering` is a command component. A message carries one entry for each mob in each tick | 11 |
| `PendingHits` | stays a resource. Its push parameter gives each hit its sequence, and its filter sets exist today | |
| `Damaged`, `Died` | stay public messages of the damage plugin. The apply of the hits writes them in the order of the queue, and their readers run in `DamageSet::PacketReport` and `DamageSet::Report`, and in the report set of `CommandSettle`. `Died` keeps its field `position`, which the apply takes from the hit entry | 6 |
| the outbox of the pass | stays `Parallel<Vec<PassEntry>>`; the drain sends the messages | |

The apply function of an owner takes `ResMut<Messages<T>>` and drains it into a buffer that the
owner keeps. It uses no `MessageReader`. So each of its call points in the schedule consumes a
message one time. The buffer is the list of section "Components and owners", and the sort works on
it. A body request that waits for its body goes back into the messages with its field `attempt`,
so the buffer holds no request after the apply. A source uses `MessageWriter`, and a
host uses the same type. So a request needs no resource type and no system parameter of its own.

**A request type has one reader.** Only the apply function of the owner drains a request type. A
drain removes the message for each other reader. So a `MessageReader` of a request type in another
system is a defect. It sees a request only when it runs between the send and the next drain. A
filter is not such a reader: it takes `ResMut<Messages<T>>` before a call point. The check
`component-owner` knows the three roles of a request type.

**`Damaged` and `Died`.** They are temporal facts, and each feature that reacts to a hit or to a
death reads them. `Damaged` holds the target, the source of the damage and the report of the hit.
`Died` holds the target, the source and the death position.

- `Died::position` stays. It is a fact of one instant: the position of the target when the hit
  that kills it applies (DMG-DTH-002). After the target moves, no state gives it. So it is a field
  of the temporal fact, not a copy of the position component. The eleventh text deleted the field.
- The source of the value has one owner: the hit entry. Today the apply reads `MotionState` or the
  `Transform` for it. From commit 11 the damage apply names no component of the motion plugin, so
  it cannot read `Body`. It selects a target with the filter
  `Or<(With<StepOutcome>, With<Transform>)>`: a body or a player. `StepOutcome` is open data of
  `mcrs_minecraft_engine_entity_motion_state`.
- So the hit entry holds the position of its target. The push function takes a `HitTarget`
  with the entity, its key and its position, and its caller reads them: the collect system of the pass, and from step 5 the drain, reads
  `Body` for each hit of the pass, the handler of an
  attack packet reads the target that it checks, and a command reads its target. Each of them
  reads the target today. The apply copies the field into `Died` for a hit that kills.
- This shape has the least code: one field, one argument, and no read of the apply. Two other
  shapes exist. A position in `StepOutcome` is a stored copy that the pass keeps current in each
  step. A damage plugin that is generic over a position source adds a trait for one read.
- The field is no stored copy. A caller writes it one time, at the push. No system updates it and
  no reader takes it as the position of the entity. It lives until the apply of its hit. A
  knockback holds the position of the attacker in the same way (PHY-CMP-015).
- The position at the push equals the position at the apply, because no system moves a target
  between the two. The drain pushes after the pass, and `apply_body_requests` of `WorldWrite` runs
  after the apply. The handlers of the attack packets push after the accepted moves of the
  players, and the body requests of that phase apply after the hits. The damage plugin and the
  motion plugin state these edges.
- A hit of a command applies in the run of `CommandSettle` directly after its command. No other
  command and no packet runs between the push and the apply. So the death position is the
  position at the command, as in the game.
- The cost is 24 bytes for each entry. Criterion 5 measures the pens scene with it.
- Step 6 gives each entity one position component. If the damage crate can name the crate of that
  component, the apply reads it at the apply, and the field of the entry and the argument go. The
  issue of step 6 states it.

**The report sets.** No `Died` and no `Damaged` is written outside a run of the apply function
that has a report set of its own, directly after it.

- The runs of this RFD are three: the run of the packet phase with `DamageSet::PacketReport`,
  the run of `WorldWrite` with `DamageSet::Report`, and the run of `CommandSettle` after a
  command, with `DamageSet::PacketReport` of that schedule. A domain that adds a run adds its
  report set.
- The twelfth text let the hit of a command wait for the run of the packet phase, because a
  settle was no run of a schedule and had no report set. Determination 11 rules that out. The
  settle now runs a schedule, and that schedule has the report set.
- A reader thus gets each fact in the phase of its hit, before a later phase changes the target.
  The death position does not need this rule: the message holds it.
- A system of a report set has a run condition on its message, never on the hit list. A reader
  that is only in `FixedUpdate` then reads the `Died` of a command in `DamageSet::PacketReport`
  of the same tick, when the hit list of that run is empty.
- A reader that runs in one report set reads each `Died` one time, also a `Died` of an earlier
  run of the tick.
- A reader that runs in several report sets is several systems for Bevy, one for each set. Each
  system has its own `MessageReader` cursor, so each one reads each `Died`. The reader then acts
  two times for one death. `drop_inventory` is such a reader: it is in `DamageSet::Report` today
  (`death_drops_plugin.rs:33` to `:41`), and a second instance in `DamageSet::PacketReport` drops
  the inventory two times.
- So a reader in several report sets keeps one `MessageCursor<Died>` in a resource of its crate.
  Each of its systems takes that resource and `Res<Messages<Died>>`, and reads through the one
  cursor. No such system takes a `MessageReader<Died>`. The same rule holds for `Damaged`.
- The lint cannot see the count of the instances. The review holds the rule.
- The one reader of the field `position` today is `drop_inventory.rs:70`, for a player.

**How a host observes or cancels a request.** Each call point of an apply function in the
schedule is a public system set of the owner crate. A host puts its filter system before that
set.

- The filter takes `ResMut<Messages<T>>`. To observe, it iterates the messages. To cancel or to
  replace, it calls `retain_requests` of the owner crate. That function drains the messages and
  writes back those that the filter keeps, in their order.
- A filter before a call point sees each request that this call point applies for the first time.
  It does not see a request that waits in the buffer for its body. It saw that request one tick
  earlier.
- This is the plugin point of the hits again: a system of the host runs before the apply and
  removes an entry.
- An effect of a command sends the same message as each other source. The filter sets of the
  owner are also in `CommandSettle`. A host that filters each request adds its system to that
  schedule too. It then sees the requests of one command before they apply. The twelfth text gave
  the requests of a command to a public apply function of the owner, with no message and no
  filter.

**The order of a run.** A source cannot rely on the call point that drains its request. A system
can send a request after the last call point of a tick. The first call point of the next tick
then drains it. The order of two such systems with no schedule order is not fixed. So each run
of `apply_body_requests` sorts its buffer. The order is a part of the request, not of the call
point. Section "The write queue" has the tag and the sort.

A body request and a player request hold a `RequestOrder`. `RequestOrder` and the sort function
are in `mcrs_minecraft_entity_key`, beside `WriterKey`, and each apply function calls that
function. The first keyed source, the knockback of a body request, adds `RequestOrder`. A health
request has no keyed source, so it holds no tag, and a stable sort by the target keeps the order
of arrival. The sort groups the requests by the `Entity` of
the target, so no apply function reads a key.

A placement has three sources: `obey_orders`, `respawn_players` and the spawn search. Each is one
serial system, and `WriterKey` has no variant that tells them apart. So each sends `Arrival`
requests, and a later placement of the buffer replaces an earlier one. `obey_orders` runs before the
first call point of `apply_player_requests`, and `respawn_players` runs before the third. The spawn
search shares the third call point with `respawn_players`, and the edge between them exists
today. `finish_spawn_searches` runs before `DamageSet::Collect`, and `respawn_players` runs after
`DamageSet::Report`. So the placement of the respawn is the later one of the buffer, and the
respawn wins, as today. Commit 7 keeps both edges.

**The hold.** `MotionHold` is a marker with two uses today. On the server, the replication
plugin holds a new body until the body has its `MotionId`. On the client, a system inserts and
removes the marker for each entity in each tick, which is a structural change on a hot path.

- The marker keeps one meaning: the replication holds this body until its first announce. It is a
  command of section "Components and owners". Its one source is the replication plugin, which
  inserts it when a body comes with no `MotionId`, and removes it when the `MotionId` comes. The
  pass, the AI and `count_timers` read it.
- A host with no replication plugin has no held body, as today. So the hold is not the test
  "no `MotionId`".
- The client does not use the marker. Its pass steps a body when `ticked` is true for the `Age`
  of the body. Section "The step test" states that test. An experience orb does not step when its
  `Age` is 1. The pass computes both tests for each body from `Ref<Age>`. `Side` selects the
  tests.
- Commit 16 deletes `hold_entities_that_do_not_step` and the use of the marker on the client.

**Bodies at rest.** The pass visits each body in each tick, also a body at rest. The author
keeps the full visit and adds no list of awake bodies.

- The rebuild visits each body in each tick (determination 2), and `think_mobs` visits each mob to
  decay its `Steering`. A list of awake bodies does not lower the order of the tick.
- The baseline tick steps 50,000 walkers and 50,000 items, all awake, in 3.64 ms on 16 threads.
  The visit of a body at rest is a part of a step: the read of `Rest` and the wake tests. So the
  author expects the full visit inside the budget of 10 ms on 8 threads. No measurement of a
  scene at rest exists. Commit 1 of step 3 adds the scenes "At rest" and "At rest, with input" to
  the bench.
- The second scene is the usual state of a world. A mob that stopped keeps a `Steering` whose
  input decayed below the threshold of PHY-INP-002. `think_mobs` still visits it and decays it,
  and the pass still tests it. The measured tick of that scene includes the AI.
- With `Rest`, a body at rest pays the visit and not the kernel. If step 8 deletes `Rest`, a body
  at rest pays a full step, and the same scene shows that cost.
- A list of awake bodies is a materialized set. Each wake cause must add to it: a request, a
  block change, a neighbour, a command, a spawn. A missed cause is a body that never moves. That
  is the incremental upkeep that determinations 2 and 9 removed from the grid.
- AGENTS.md asks for work in proportion to change. The full visit does not meet that rule. The
  exception belongs to the maintainer. The author asks for it only after the two scenes at rest
  are measured, with their numbers (open question 7). Until then the full visit is not granted.

**The start position in `StepOutcome`.** `start` is a fact of one step: the position where the step
began. It is valid only when `ticked` is true for the `Age` of the body, and nothing rebuilds it
from `Body` after the step. It stays. `StepOutcome` holds no position after the step. Step 6 makes
`start` the one value for the start of a step, also for the local player.

**The body grid.** `Regrids` with its stamp `stepped` and `GridSlot` went in step 2. Section "Cost
of the rebuild" has the rule for a tile that becomes empty.

**The local player of the client.** This is step 3b, a pull request of its own after step 3.

Today `LocalMotion` holds the whole `PlayerState` of the kernel. That value has three kinds of data:
the body, the state that the kernel carries from one tick to the next, and facts that the kernel
only reads. Each fact is a copy of another component: the key, the attributes, the sprint speed, the
effects, the flight rules of `Abilities` and the item use. `write_motion_inputs` keeps the copies
current. `Sprint` and `Velocity` are two more copies. Step 3b deletes `LocalMotion` and each copy.

- The body is `Body`, and the rotation is `Orientation`. They are the types of a
  mob, and the motion plugin owns them. So one type holds the rotation of each body. Today the
  `Transform` holds the yaw and the pitch of the local player.
- The state from tick to tick is one new component, `PlayerGait`, beside the `Gait`
  of a mob. `PlayerGait` is a value type of `mcrs_minecraft_player_motion_state`. It holds the
  pose, the timers `jump_delay`, `sprint_timer` and `jump_timer`, the previous inputs `sprint0`,
  `flight0`, `shift0`, `jump0`, `forward0` and `in_powder_snow0`, and the flags `crouching` and
  `swimming`. The kernel reads and writes these fields in each tick, so they have one access
  pattern.
- The motion plugin owns `PlayerGait` too. So `Body` has one writer crate for each
  body, and no crate outside the motion crate runs a kernel on a body.
- The value that the kernel reads and writes gets the name `PlayerMoving`, beside `Moving` of a
  mob. Today it is `PlayerState`, and the suffix `State` is for the value of an owned component.
  It has three fields: the key, the body and the gait. No component holds it. The step builds it
  for one call from the key of the local player and from the values of `Body` and `PlayerGait`. No
  client code sets the key of the local player today: `LocalMotion` holds the default key, and
  the kernel gets it. The local step passes the same default, and no component holds it. The
  follow-up issue "client entity ids" gives the local player a key.
- Each fact that the kernel only reads is a field of one new value, `PlayerStats`: the attributes,
  the speeds, the effects, the flight rules and the item use. The server sets each of them, and no
  component holds the value. `PlayerInput` keeps what the player and the host give: the keys, the
  rotation and `MoveRules`. So each fact has one place in the signature of the kernel. The names can
  change in review.

```rust
pub struct PlayerMoving {
    pub key: EntityUuid,
    pub body: BodyState,
    pub gait: PlayerGaitState,
}

pub struct LocalInput {
    pub keys: Keys,
    pub rotation: OrientationState,
}
```

**The local step.** It is a private system of the motion crate, generic over `S: BlockSource`, as
the pass is. It selects the entity that has `PlayerGait`.

- The step builds `PlayerStats`. The attributes are `MotionAttributes::of` of `Attributes`. The
  flight rules are `may_fly` and `flying_speed` of `Abilities`. The effects and the item use come
  from their components, and they are the defaults until their domains exist.
- The step builds the facts of the player as `walk` does today: the spectator fact from
  `PlayerGameMode`, and the sleep, the fall flight and the spin attack from `SyncedData` of
  `mcrs_minecraft_entity_visual`. The motion crate depends on both crates for other reads.
- The speeds come from the function `speeds` of today, as a call in each tick. It reads the
  instances and gives the walking speed and the sprint speed: the value with the sprint modifier
  removed, and the value with it put. It needs no sprint flag. So the kernel has both speeds before
  an edit of the sprint modifier acts.
- The step builds the `PlayerInput` of the tick from the commands `LocalInput` and `MoveRules`. It
  builds `PlayerMoving`, runs `tick_player`, and writes the body, the gait and the rotation back,
  each only when it differs. The motion crate takes a dependency on `mcrs_minecraft_player_tick`,
  on `mcrs_minecraft_player_motion_state` and on `mcrs_minecraft_game_mode`, for `Abilities`. Each
  is a crate of layer 4.
- `walk` of `mcrs_minecraft_client_local_player` goes, as `step_simulated_entities` of
  `mcrs_minecraft_client_entity` goes in commit 11. The client gives the motion plugin one block
  source, over `ColumnStore` and `ClientPhysicsTables`, and the pass and the local step both take
  it. No system of a client crate runs a step.
- The motion crate has a plugin for this step, which only a client or a bot adds. It holds the
  local step and `apply_local_requests`. The server adds no part of it.
- The pass does not step the local player. The row function gives no row for the type of a
  player, and the query of the pass has the filter "no `PlayerGait`". So the selection does
  not need `Rest`, which step 8 can delete. The filter also shows Bevy that the pass and
  the local step take different entities.
- `write_motion_inputs` goes. No system pushes a value into the state of the kernel.

**The input of the local player.** `LocalInput` is a command, as `Steering` is for a mob. It holds
the keys and the wanted rotation. The input plugin of `mcrs_minecraft_client_local_player` is the
one writer of `LocalInput` in the client. A bot adds its own plugin in place of that plugin, so a
world has one writer.

- The keys have two sources today, and `walk` merges them: `MovementInput`, which the application
  and the developer tool write, and `ScriptedInput` of `mcrs_minecraft_client_world`, which the
  control crate writes. Both stay resources of their sources. The tick system of the input plugin
  merges them by the rule of today and writes the keys of `LocalInput`. No other system writes
  `LocalInput`. The tick system also clears the move keys of a dead player, as `held` does today,
  from `Has<Dying>`.
- The look has one message of the input plugin, with two kinds. A turn is relative: it adds to the
  rotation. A facing is absolute: it sets the rotation.
- The look system of the input plugin reads the message in each frame. For a turn, it adds to one
  resource of the plugin, the pending turn. For a facing, it sets the pending turn to zero and
  sends `BodyWrite::Rotation`. The pending turn has a private field and a public read, for the
  camera.
- Each writer of the rotation of today is a source of that message, and none writes a rotation:
  - `apply_mouse_look` of the application (`input.rs:283` to `:298`) sends the turn of the frame.
  - `look` of `mcrs_minecraft_client_control` (`controlled_client.rs:246`) sends a facing.
  - `fly_scripted` of `mcrs_minecraft_client_dev` (`dev_flight.rs:50`) adds 180 degrees to the yaw
    that it reads. It sends a turn of 180 degrees, and reads no rotation.
  - The look override at the accept of a teleport (`local_player_plugin.rs:143`) is in the crate
    of the input plugin. It sends a facing. The position override beside it (`:137` to `:139`)
    sends `BodyWrite::Position`.
- The tick system of the input plugin runs after `apply_body_requests` and before the local step.
  It sets the wanted rotation to `Orientation` turned by the pending turn, and then sets
  the pending turn to zero. So the plugin makes the wanted rotation from the current rotation in
  each step, as the AI does.
- The local step sets `Orientation` to the wanted rotation, as the pass does from
  `Steering`.
- A teleport of the server sends `BodyWrite::Teleport`, with the relative flags of the packet.
  `apply_body_requests` computes the position, the velocity and the rotation from the stored
  values. The tick system of that tick reads the new rotation, so the step keeps the rotation of
  the teleport. No system uses change detection to tell a request from a step.
- The reply to a teleport holds the position and the rotation after the teleport. Its system runs
  after `apply_body_requests` and reads the stored values.
- A frame of the camera reads `Orientation` and turns it by the pending turn. Each reader
  of a tick reads `Orientation`.
- `MoveRules` is not a field of `LocalInput`. It stays its own command with its own source, and no
  component holds a copy of it.

**The other writers.**

- `Sprint` goes. The truth of the sprint state is `sprint0` of `PlayerGait`, and the camera reads
  `PlayerGait`. `give_sprint_modifier` stays the one sender of the sprint modifier. It runs
  after the local step and reads `sprint0` and `Attributes`. It compares `sprint0` with the
  presence of the sprint modifier in the instance of `movement_speed`. On a difference it sends
  the `AttributeEdit` that puts or removes the modifier. It keeps no state of its own. So it
  serves each writer of the gait and each writer of the instance: the step, a local request, and
  a packet of the server that replaces the modifiers. Today it reads `Changed<Sprint>`.
- The seventh text kept `Sprint` as a projection for two readers of `Changed<Sprint>`:
  `give_sprint_modifier` and `write_motion_inputs`. The first reads the gait, and the second goes,
  so no reader needs the projection.
- The flight state is one: `flight0` of `PlayerGait`. The velocity is one: the velocity of
  `Body`. `Velocity` goes from the local player. So a slow of the attacker and a reset
  cannot change one copy and not the other.
- Each other writer of the body sends a body request, as the receive systems do for each other
  entity. A teleport sends `BodyWrite::Teleport`. The slow of an attacker multiplies the velocity
  (`block_breaking.rs:210`), so it sends a relative kind, `BodyWrite::Scale`. A login or a respawn
  sends an absolute kind, `BodyWrite::Reset`, which gives a new body at a position. Step 3b has the
  first source of `Scale`, of `Reset` and of `Rotation`.
- Each other writer of the gait sends a local request: the reset of the gait at a login or a
  respawn, the flight state from the abilities packet, from the game mode event and from the
  developer tool, the stop of the sprint of an attacker, and a received pose. A local request is a
  message of `mcrs_minecraft_engine_entity_motion_state`, and it holds the order tag of each
  request. `apply_local_requests` of the motion plugin applies it.
- The pose has two sources, and the later write wins (POSE-CLI-001). A pose in the entity data of
  the local player is a local request. The motion plugin applies it after the receive systems and
  before the local step, so the move of that tick uses the received pose. The selection of the step
  at the end of the tick then replaces it. So the received pose is an input of the owner, not a
  second writer.
- The pose of the local player has one place: `PlayerGait`. Today the packet observer
  writes the received pose into `SyncedData` and into `LocalMotion`, and `walk` then selects a pose
  only in `LocalMotion`. The third-person view reads the pose of `SyncedData`, so it shows the
  received pose and not the selected one. After step 3b the receive path writes no pose into
  `SyncedData` for the local player, and `place_local_player_body` reads `PlayerGait`.
- The systems of one tick, in order: the receive systems; `apply_body_requests`;
  `apply_local_requests`; the tick system of the input plugin; the capture of the previous
  position; the local step; `give_sprint_modifier`.
- `eye_height` takes the pose and the scale as values, from `PlayerGait` and `Attributes`.
- `PreviousPosition` is the position at the start of the step, for the interpolation of a frame.
  The capture system of `mcrs_minecraft_client_local_player` is its one writer. It runs after the
  two apply systems. So a teleport or a reset is in the value, and no frame interpolates over it.
  The component gets a private field and a public read. Step 6 deletes it.
- The `Transform` of the local player is a copy of the position and of the rotation until step 6.
  One system of `mcrs_minecraft_client_local_player` writes it after the local step, from
  `Body` and `Orientation`.

The prediction log follows the same split. No crate uses `mcrs_minecraft_move_predict` yet.

- A candidate of the log holds a `PlayerStats` beside its `PlayerMoving`. The log is a value of a
  rules crate, not a component.
- `Change::Attributes`, `Change::Effects` and `Change::Abilities` stay. The search of the log tries
  each tick at which the server can have applied a change (`candidates.rs:281` to `:288`). So the
  input of a past tick cannot hold these facts, and a change must stay an entry of the log.
- A change of the attributes or of the effects acts on the `PlayerStats` of the candidate. A change
  of the abilities sets the flight rules there and `flight0` in the gait.
- `ClientTick::sprint`, `ClientTick::flight` and `ClientTick::item_use` stay. Each is a value that
  the client reported, and the search tries it against the value of the candidate.
- `Change::Motion` and `Change::Impulse` stay: they change the body.

Step 3b deletes `LocalMotion`, `Sprint`, `walk`, `write_motion_inputs`, the `Velocity` of the local
player, the write of the received pose into the `SyncedData` of the local player, and each write
of a rotation outside the motion plugin.

**A check for the owner rule.** The author proposes one lint of `mcrs_lint`, `component-owner`.
This text states the rule only.

- The lint is a part of the driver in `lints/`, which reads each system through the compiler. A
  scan of the source text is not enough. A type alias of a query, such as `Defended` of today, and
  a derived `SystemParam` hide the mutable access from a text scan.
- The lint reads each system outside tests. It records each pair of a type and a crate where the
  crate takes mutable access to a component or a resource of this workspace. Mutable access is a
  mutable query item, `ResMut`, an insert or a remove. It also records each access to a request
  message.
- A tracked list has one line for each type: the type and the set of crates that can write it. A
  pair that is not in the list fails the lint. A type with no line can have one writer crate.
- The set has one crate for an owned type. It has two crates where the owner differs by side or by
  entity, and the line says which: `Age` has the motion crate and the visual tick crate, by side.
  `Transform` has the player motion crate for a player and the local player crate for the local
  player, by entity. The lint checks the crate, and the review holds the side and the entity.
- No owner crate has a public system parameter that holds mutable access to an owned component.
  The lint fails such a parameter. So each owned component has one line with one crate: `Body`,
  `Gait`, `PlayerGait`, `Orientation`, `NoGravity`, `Travel`, `Rest`, `Health`, `HurtTimers`,
  `Dying`, `HitRecord`, `Air` and `Attributes`. The list has no line for a generic type.
- A command has its one source and the crate of the owner in its set.
- A request message has three roles. The owner drains it: its apply function takes
  `ResMut<Messages<T>>` in the owner crate. A source sends it: a `MessageWriter<T>` is a source in
  each crate, and the lint allows it. A filter observes or cancels it: a system outside the owner
  crate that takes `ResMut<Messages<T>>` and runs before a call point set of the owner. The list
  names each filter system of this workspace.
- A `MessageReader<T>` of a request type outside the owner crate fails the lint.
- The lint cannot read the schedule. It holds the name of each filter system, and the review holds
  the order of that system before the set.
- The driver generates the first list from the violations of today, as a list of exceptions. The
  maintainer approves each line. A pull request only removes lines; it never adds one without the
  maintainer.

**Out of scope, tracked separately.** The same read found items in other domains: the game mode of a
player and the flight flag of a save, the teleport, the inventory and the menus, the world columns
and their lifecycle, the block ticks, the login, the chat and the interface of the client, the
entity ids of the client, and three uses of shared ownership or of a string lookup. Each gets its
own issue. This RFD decides none of them. The issue "client entity ids" is to be opened; section
"The client" states what it must do.

The read also found three facts of a mob or an item with more than one copy: the age of an item (2
copies), the fact "no AI" (2) and the panic state (4). The panic state and "no AI" are in the domain
of this RFD. Commit 15 leaves one of each: the field of `AiMemory`, and `Travel`. The age of
an item is not in this domain. Issues #1319 and #1322 track it.

### Levers of a host

A host changes the motion of a mob through the data of the game, not through a parallel
mechanism:

| Lever | How |
|---|---|
| speed, step height, gravity, scale, jump strength | an `AttributeEdit` for a modifier or a base |
| the move of a mob | its own AI type in `think_mobs<A>` writes `Steering` |
| a position, a velocity, the on-ground flag, `NoGravity`, an impulse, a knockback, a teleport | a body request |
| a rotation | a body request, from step 3b |
| no travel | a body request; the variant comes with the first host that sends it |

This RFD decides issue #1295, the levers of the local player. They are one component, `MoveRules`
(new), a value type of `mcrs_minecraft_player_motion_state`:

```rust
pub struct MoveRules {
    pub speed_factor: f32,
    pub sprint: Lever,
    pub jump: Lever,
    pub pose: Option<Pose>,
}

pub enum Lever {
    Free,
    Forced,
    Blocked,
}
```

- The default is `1.0`, `Free`, `Free` and `None`, which is the game.
- `speed_factor` is from 0 to 1, and the kernel clamps it. It multiplies the sideways and the
  forward input, where the item multiplier of PHY-INP-001 does. The length of the input has a
  limit of 1 (PHY-INP-001 step 6), so a factor above 1 has no meaning there. A higher speed is an
  attribute modifier of the server.
- `sprint`: with `Blocked`, the start conditions of PHY-INP-008 are false and the sprint state
  stops (PHY-INP-009). With `Forced`, the sprint state is on in each tick, and the conditions do
  not stop it.
- `jump`: with `Blocked`, the jump input of the step is false. With `Forced`, it is true.
- A `pose` replaces the pose that PHY-BOX-006 selects.
- `MoveRules` is a command: its one source is a system of the host, and the component is on the
  player entity.
- `MoveRules` is a field of `PlayerInput`, the value of one call of the kernel. The step of the
  local player puts the component into the input of the tick. The prediction log holds the inputs
  (`ClientTick::input`), so a replay uses the rules of each past tick.
- It is not a part of `AttributeInstances`. `update_attributes` replaces the modifiers of an
  instance on the client, so a modifier that only the client adds does not last. A
  `jump_strength` of 0 does not stop a jump with `jump_boost` (PHY-INP-005).

The server has the same type on its player entity, and server code that checks or replays a move
reads it there. The game has no packet for these rules. So the value of the server comes only
from a channel of the host: the host sets the component on the server, sends it to its own
client, and its system on the client writes the component. For a vanilla client there is no
source. The server then keeps the default and uses the levers of the game (PHY-INP-025): an
attribute, an effect, the food level.

A bot on a vanilla server sets the component only on its side. Each rule gives an input that a
vanilla client can also give, except a pose that the server does not select. The server accepts
a sprint state with no test (PHY-INP-025). So the bot gains no new motion: it gets one place for
these rules, and its prediction uses them.

Issues #1293 and #1294 touch no component of this RFD.

### Extension points for planned features

This section is a proposal of the author. An outside contributor builds the features of this table
on the model of this RFD. Each row names the public point that the feature uses. A feature never
takes mutable access to an owned component, and it never needs a component that this RFD deletes.
When a feature needs a write that no request kind has, the kind comes to the owner crate with that
feature, as each kind comes with its first source.

"Yes" means that this RFD has the point, and the commit or the step is in the row. "With the
feature" means that the pull request of the feature adds the point, in the shape and to the owner
of the note. A point with no reader today does not come before its feature.

| Feature | Reads | Sends or owns | Owner of the target | In this RFD |
|---|---|---|---|---|
| The fluid contact of an entity | the blocks | a fluid contact with one owner for each entity (note 1) | not fixed here | with the fluid feature, after step 6. This RFD fixes no shape and no owner |
| Fluid buoyancy and drag | the blocks, through the collision world of the step | nothing: it is a part of the kernel (note 1) | the motion plugin runs the kernel | with the feature, after step 4 |
| Air supply | the fluid contact of note 1, `EntityType`, the effects | nothing: `Air` is an owned component of the damage plugin, and the air step is its system (note 2) | the damage plugin | with the feature, in the damage crate. `spawn_health` and the health requests: yes, commit 5 |
| Drowning damage | `Air` | nothing outside the owner: the air step pushes the hit (note 3) | the damage plugin | the push function: yes, commit 6. The apply point of a hit of the base entity tick: with the feature |
| The swimming pose and its replication | on the client, the pose of `PlayerGait`. On the server, `PlayerSprinting` and the fluid contact of the player | nothing new: the pose select of the server in `PoseSystems::Select` writes the pose, and `publish_pose` sends it | the owner of the pose of today | yes: `PlayerGait` in step 3b; the public read of `PlayerSprinting` in commit 7. The fluid contact: with the fluid feature |
| The fall distance of a player of the server | the accepted moves | the component `PlayerFall` (note 7) | the player motion plugin | with the feature that reads it |
| Experience for a mob kill | `Died` with its position; `EntityType` of the target; the last hit by a player and its tick (note 6) | the spawn of an orb, through its spawner and `spawn_body`; an award request of the experience domain | the motion plugin for the body of the orb | `Died` stays; `EntityType`: yes, commit 11b. The last hit by a player: with the feature |
| Experience for a block break | the fact of the block domain for a broken block | the same spawn of an orb | the same | the spawn: yes. The fact of the block domain is not a part of this RFD |
| Footstep, swim and splash sounds | the message `StepFact` (note 4) | a sound request of the sound domain | the sound domain | with the feature, from step 5 |
| The view bob and the swim amount of a player model | the pose and the horizontal move of the entity | nothing: they are derived values of the visual tick (note 9) | the visual tick plugin | the swim amount: yes, it exists. The bob: with the feature, in the visual tick. No field of `PlayerGait` holds them |
| Hurt and death sounds | `Damaged` and `Died` in the report sets; `EntityType` of the target | a sound request of the sound domain | the sound domain | yes |
| The hurt of the local player on the client: camera tilt, interface | the message `EntityDamaged` of `mcrs_minecraft_client_entity` (note 8) | nothing | none | yes: the message exists |
| Attack sounds; hit, critical and sweep particles | `Damaged` in `DamageSet::PacketReport`; the facts of the attack: the charge, the critical flag and the sweep (note 5) | a sound request or a particle request of its domain | that domain | `Damaged`: yes. The facts of the attack: with the feature |
| Attribute modifiers of the equipment: attack damage, attack speed, armor | the slot changes of the equipment slots (note 10) | an `AttributeEdit` that puts or removes a modifier, in `AttributeSources` | the attribute plugin | the edit and the set: yes, commit 9. The equipment source: with the feature |
| Charged and uncharged damage | `Attributes` for `attack_damage` and `attack_speed`; `AttackCounter` | the amount of the hit that the attack handler pushes | the damage plugin | yes: the handler reads the instance at the attack, with no copy |
| Knockback | the hit report | the field `Knockback` of the hit entry. A host sends `BodyWrite::Knockback` | the damage plugin composes it; the motion plugin applies it for a body; the attack crate sends the packet of a player | yes: commit 8 for the body request, step 5 for the field |
| The arm swing of the client, in the first-person and the third-person view | one swing component for each entity (note 11) | nothing | the swing domain | no: not a domain of this RFD |
| The position reminder of 20 ticks | on the client, `Body` and `Orientation` of the local player. On the server, `Body` of an entity | the move packet of the client, or the position sync of the replication. The counter is private state of the system that sends | none: the feature writes no body | yes: step 3b on the client, commit 11 on the server |

Notes:

1. **The fluid contact.** No type has it today. No file of `mcrs_minecraft_entity_tick` or of
   `mcrs_minecraft_motion_state` names a fluid. The kernel of a player has the flag `swimming` of
   the gait, and no fluid contact. Buoyancy and drag change the velocity inside the step. So they
   are code of the kernel in the rules crates, generic over the collision world and `BodyView` as
   the kernel is today, not a plugin beside the pass.

   This RFD fixes no shape and no owner for the contact. The shape depends on step 6. That step
   gives each entity one position component, and its issue states whether a player of the server
   gets `Body`. With `Body` on a player, the contact can be state of the step for each entity.
   Without it, a player needs a second write path. So the pull request of the fluid feature comes
   after step 6, and it states the shape then.

   The eleventh text fixed a component `FluidContact` with public fields and two owners. This text
   keeps only what each shape must meet:

   - Each entity has one place for the contact, and each kind of entity has one writer crate.
   - A reader outside the step needs two flags: in water, and the eye in water (ENV-AIR-002). A
     flag for lava and the height of the fluid come with their first reader.
   - No reader computes the contact again from the position and the blocks.
   - The damage plugin names no component of the motion plugin.
   - For a body, the kernel reads the contact of the last step and writes the contact of this
     step. So it is state of the step. It joins the state hash, and its commit is not a
     `refactor`.

   A block can change at a player that does not move. The spec author states whether the contact
   of the player changes in that tick (open question 18).
2. **The air supply.** `Air` is an owned component of the damage plugin, in the shape of `Health`.
   The tenth text made it a component of the plugin of the feature. Three facts decide for the
   damage plugin:

   - Each living entity has an air supply, a mob too. The entity data and the save hold it
     (ENV-AIR-001).
   - Its change is a step of the base entity tick (ENV-ORD-001). The damage plugin runs that tick:
     `count_timers` for an entity that is not a player, and the two sets of a player.
   - The step ends in a hit. With the owner of the hit list as the owner of `Air`, no second crate
     writes the component.

   The shape:

   - `spawn_health` inserts `Air` beside `Health`, with the maximum for a new entity and with the
     value of the save for a loaded entity. So a mob and a player get it at the same place.
   - A health request of the kind reset sets the maximum. The kind set of the client sets the value
     of the entity data. So a respawn needs no system
     of its own for the air, and no reader watches `Dying` for a reset. Today `reset_file_state`
     of `respawn_players.rs` sets the field `air` of `PlayerFileState` by hand. That write goes
     with the feature, and the field is only the form of the save.
   - The air step is one system of the damage crate, in a plugin of its own that a host can leave
     out. It reads the fluid contact of note 1, `EntityType` and the effects, and calls one
     function of `mcrs_minecraft_damage` for ENV-AIR-002 to ENV-AIR-006. Note 3 states where it
     runs.
   - The air step names no component of the motion plugin. So the home of the contact is a crate
     that the damage crate can name. The pull request of the fluid feature states it.
   - The pull request of the feature states the cost model of the step: a visit of each living
     entity with a test of two values, or a work list that `StepFact` of note 4 feeds. A
     measurement decides.
3. **The apply point of an environment hit.** A source never calls the kernel `hurt`. It pushes a
   hit, and the damage plugin applies it. The air step pushes the drowning hit through the one
   push function of the hit list, and a game rule gates it. ENV-ORD-001 of
   `environment-damage.md` puts the drowning hit in the base entity tick, after the fluid contact
   update and before the decreases of DMG-HIT-006. `docs/damage.md` leaves the systems of that
   step to the issues of that specification, and this RFD fixes no place. The public sets of the
   damage plugin that exist are the two chains of the hits, `DamageSet::Count`
   and `DamageSet::PlayerCount`. A new run of the apply function gets
   a report set of its own, directly after it, as section "The report sets" states. That run is
   before the pass. So a hit of the base entity tick gives the death position before the travel
   step of the same tick, as the example of DMG-DTH-002 asks. The air step is in the damage crate
   and cannot read `Body` for the position of its push. It comes after step 6, whose issue states
   the crate of the one position component. Section "The health and the timers", step 6, has the
   place for a player.
4. **The step fact.** `StepOutcome` holds the start position and the result of the kernel: landed,
   stuck in a block, bounced. It has no footstep, and a reader of sounds must not visit each
   body. The kernel already records the step on a block as a `BlockAction`, which the pass drops
   today.

   The feature adds one public message of `mcrs_minecraft_engine_entity_motion_state`, `StepFact`.
   It is a temporal fact: the entity and one kind. The kinds are a footstep on a block, a swim
   stroke, "entered water" and "left water". It has three writers, one for each kind of entity,
   and no second message exists for the same fact:

   - From step 5 the pass appends to the outbox. The feature adds one variant of `PassEntry`, and
     the drain sends the messages in key order.
   - For a player of the server, the player motion plugin sends the message from an accepted move.
   - On the client, the local step sends it for the local player.

   The distance counters that select a footstep are state of the step. They are fields of
   `GaitState` and of `PlayerGaitState`, which the kernel writes. So they join the state hash and
   the state of a prediction candidate, and their commit is not a `refactor`. For a player of the
   server they are private fields of `PlayerFall` (note 7). No reader computes a footstep from a
   change of the position, and no reader compares the contact of two ticks.
5. **The facts of an attack.** The handler of the attack packet in
   `mcrs_minecraft_vanilla_player_attack` computes the charge, the critical flag and the sweep. No
   public fact holds them today, and this RFD adds none: the attack plugin is their owner. A
   feature inside that crate reads them directly. A reader outside it needs a message of that
   crate, which the feature adds.
6. **The last hit by a player.** The experience of a kill uses the damage source of the death and
   the time since the last hit by a player (DMG-DTH-002, XP-DRP-001). `HitRecord` holds the tick,
   the damage type and the strike count of the last hit, and no attacker. The fact belongs to the
   hit record: the kernel `hurt` writes it at an accepted hit whose cause is a player. The feature
   adds the fields there, and a reader takes them from `HitRecord`.
7. **The fall distance.** It is authoritative: it adds up over the moves, and a save keeps it. Each
   entity has one place for it.

   - A body holds it in `Body`, which the kernel writes. That exists.
   - A player of the server has only the field `fall_distance` of `PlayerFileState` today. No
     system adds to it, and `reset_file_state` of `respawn_players.rs` sets it by hand. Two other
     sites pass the literal 0 to a block query (`player_pose.rs:69`, `spawn_blocks.rs:85`).
   - The feature that reads the fall distance of a player adds `PlayerFall`, an owned component of
     the player motion plugin in `mcrs_minecraft_engine_player_state`. The type joins `movement.rs`,
     the file of its writer, so the crate keeps 15 entries.
   - It has two write paths, both in the owner. `process_movement` changes it for each accepted
     move. `apply_player_requests` sets it for a placement: a placement request states "keep" or
     a value. A respawn sends the value 0, and a load sends the value of the save.
   - So the hand write of `reset_file_state` goes, the field of the file is only the form of the
     save, and each block query of a player reads the component.
   - Step 6 gives a player its one position component. If that component is `Body`, the fall
     distance of a player moves into it, and `PlayerFall` keeps only the step counters of note 4.
     The issue of step 6 states it.
8. **The hurt of the local player.** A reader must not compare the health of two ticks: a heal and
   a hit in one tick give no change, and a set of the health at a respawn is no hit.
   `EntityDamaged` is the temporal fact. The receive system of the damage event packet writes it
   for each entity, also for the own player, with the damage type, the cause and the source
   position. A camera or an interface system reads it and tests the entity. The receive system of
   the hurt animation packet drops the direction of that packet today. A reader that needs the
   direction gets a second field or a message of the same crate from that one receive system,
   with the feature.
9. **The walk distance and the swim amount.** They are two different kinds of value.

   - The swim amount and the bob of a view are presentation. The visual tick derives them from the
     pose and from the move of the entity. `PlayerPoseTicks` of `mcrs_minecraft_entity_visual`
     holds the swim amount today, for each player model, and the visual tick is its one writer.
     The first-person view reads the same value. A bob value comes to the same place. They are not
     fields of `PlayerGait`: the
     kernel does not read them, and a replay must not hold them.
   - The distance that selects a footstep is state of the step (note 4).
10. **The equipment source.** The modifiers of an item in an equipment slot are a source of
    attribute edits, as the sprint is. The source is one system of a vanilla crate in the set
    `AttributeSources`. It reads `SlotChanged` of `mcrs_minecraft_engine_slots` for an equipment
    slot, and sends one `AttributeEdit` to remove the modifiers of the old item and one to put the
    modifiers of the new item. It writes no component and keeps no copy of the modifiers. A mob uses
    the same system when its equipment sends the same
    message.

    The source must also send its modifiers when no slot changes: at a load, and after an edit of
    the kind "clear each modifier" or "reset to the bases". The feature states which of two ways
    it takes, with a test of a respawn in armor: the source reads the edit, or the sender of the
    edit sends the slot changes again (open question 19).
11. **The arm swing of the client.** The swing is not a domain of this RFD. `SwingTracker` of
    `mcrs_minecraft_swing` is the value, and the server holds it in the components of
    `mcrs_minecraft_vanilla_swing` and in `MobSwing`. The rule for the client is that of AGENTS.md
    for a fact of both sides: one swing component for each entity and each hand, in the shared
    crate, which the client writes from packets and input. The first-person and the third-person
    view read that component, and neither holds a timer of its own. No issue owns the client part
    today. The author opens one before the feature is built.

**Outside this RFD.** The same review found needs in nine other domains: sound (#136, #905),
particles (#137), weather (#740, #341), lightning, the dig rate, experience (#112, #114), the
client options, fence connections and the audio sink. Each one is a separate issue or RFD, and this
RFD decides none. Each follows one rule: one message for a fact, one owner for a state, and one
kernel for a rule of both sides. A row of the table above that sends a sound, a particle or an
award uses the one request message of that domain.

### Kernel outline

The outline is a proposal of the author. Names can change in review.

```rust
pub struct Moving<'a> {
    pub key: EntityUuid,
    pub kind: &'a MotionRow,
    pub body: &'a mut BodyState,
    pub age: Age,
    pub rest: &'a mut RestState,
    pub no_gravity: bool,
    pub living: Option<LivingMoving<'a>>,
}

pub struct LivingMoving<'a> {
    pub steering: Option<&'a Steering>,
    pub gait: &'a mut GaitState,
    pub orientation: &'a mut OrientationState,
    pub attributes: MotionAttributes,
    pub effects: MotionEffects,
    pub travel: TravelState,
    pub walks_on_powder_snow: bool,
    pub liveness: Liveness,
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

- `Moving` holds borrows of one query item. It copies no component. `attributes` and `effects` are
  values that the pass computes for this step; no component holds them.
- `steering` is `None` for a body with no AI, in the dying state or with `Travel` closed.
- `liveness` is the enum `Liveness { Alive, Dying }` of `mcrs_minecraft_entity_tick`, not a bool.
  The pass gives `Dying` for a body with the component `Dying`.
- `walks_on_powder_snow` has no writer today. It is an input that the pass passes as false, until
  the equipment domain computes it from the boots.
- `BodyView`, `CollisionWorld` and `push_entity` stay as they are. The pass gives `BodyGrid` to
  every body. A body outside the grid, such as an item, has no own row and gets no push.
- `EntityState` and `Living` go. `MotionAttributes` and `MotionEffects` stay as values.
- `kind` borrows the row of `MotionKind` until commit 14. After it, `kind` borrows the row that the
  caller builds from the entity type.

### The write queue

This section is a proposal of the author.

A request to an entity goes to the owner of the component. There are four lists, one for each
kind of request:

- **Hits.** `PendingHits` becomes this list; its name can change in review. The damage plugin
  applies it.
- **Body requests.** `EntityWrites` becomes the message `BodyRequest` of
  `mcrs_minecraft_engine_entity_motion_state`. The motion plugin applies it.
- **Player requests.** A message of `mcrs_minecraft_engine_player_state`: a placement and a sprint
  stop. `apply_player_requests` applies it.
- **Health requests.** A message of `mcrs_minecraft_engine_damage`: a reset and a set. They are not
  hits. A load is not a request: `spawn_health` inserts the values of the save.

A source does not build a hit entry. The hit list has one push function, which takes a
`HitTarget` (the target, its key and its position) and the value, and gives the sequence. No system
parameter wraps the function: each caller reads its target already (see "`Damaged` and `Died`"). An effect
of a command holds `&mut World`, so it calls the function on the resource. It only pushes: the
run of `CommandSettle` after the command applies the hit (section "The effects of a command").
No other code makes a sequence. The three kinds of request are Bevy messages, and a source sends one
with `MessageWriter`. Section "The other components of the same domains" states why the hit list is
not a message.

```rust
pub struct HitEntry {
    pub target: Entity,
    pub target_key: EntityUuid,
    pub position: DVec3,
    pub writer_key: WriterKey,
    pub sequence: u32,
    pub hit: Hit,
    pub crowd: Option<CrowdCount>,
    pub knockback: Option<Knockback>,
}

#[derive(Message)]
pub struct BodyRequest {
    pub target: Entity,
    pub order: RequestOrder,
    pub write: BodyWrite,
    pub attempt: RequestAttempt,
}

pub enum RequestAttempt {
    First,
    Waited,
}

pub enum RequestOrder {
    Keyed(WriterKey),
    Arrival,
}

pub enum BodyWrite {
    Position(DVec3),
    Velocity(DVec3),
    OnGround(bool),
    NoGravity(bool),
    Impulse(DVec3),
    Teleport(BodyTeleport),
    TeleportVelocity(BodyTeleport),
}

pub struct BodyTeleport {
    pub teleport: Teleport,
    pub rotation: OrientationState,
}
```

Each variant has a source today. The first four are absolute, and the last three are relative.

| Variant | Kind | Source of today |
|---|---|---|
| `Position`, `Velocity`, `OnGround` | absolute | the move packets and the motion packet of the client (`receive_movement.rs:332`, `:358`, `:389`, `:411`) |
| `NoGravity` | absolute | the entity data of the client (`receive.rs:235`) |
| `Impulse` | relative: it adds to the stored velocity | the packet that adds a motion (`receive_movement.rs:253`); the knockback of a mob, which sends the change of the velocity |
| `Teleport` | relative: each relative flag of the packet adds to a stored value | the teleport packet of an entity (`receive_movement.rs:182` to `:196`) |
| `TeleportVelocity` | relative: the velocity part of `Teleport` only | the teleport packet of an experience orb on a path, when the packet has a relative velocity flag or the flag that turns the velocity; the path of the orb moves its position |

- A move packet of an entity is absolute. The receive system decodes its delta against
  `delta_base` of the visual `Motion`, a value of its own crate that it writes at once
  (`receive_movement.rs:52` to `:56`). It reads no body for it.
- `Teleport` holds a `BodyTeleport`: the `Teleport` value of `mcrs_minecraft_player_motion_state`,
  with its flags, and the rotation of the packet.
  The owner applies it with `apply_teleport` of that crate. So
  `mcrs_minecraft_engine_entity_motion_state` depends on that crate from commit 11.
- `apply_teleport` takes `&mut PlayerState` and `&mut Orientation` today, and the receive system
  builds a default `PlayerState` for an item. From commit 11 the function takes the body and the
  rotation as two borrows. A client entity that the pass steps has no `Orientation`: its
  rotation is in the visual `Motion`, which the receive system writes at once. So the request
  holds that rotation as a value, for the flag that turns the velocity. For a body with
  `Orientation`, the owner takes the stored rotation.
- The visual `Motion` of a client entity holds a copy of the position until step 6. The receive
  system of a teleport reads the pending body to select a snap or a path for that copy. So that
  read has each request of the same frame. The implementer checks each such read in commit 11,
  as the note below the commit table states.
- `Travel` has no source, so it is not a variant. A kind comes with its first source. Step 3b adds
  three variants with their first sources: `Rotation`, absolute; `Reset`, absolute, a new body at
  a position; and `Scale`, relative, which multiplies the stored velocity.

The text up to the body requests is about the hits.

One apply function serves each apply point, and it has no order mode. It applies the entries in
the order of the queue. A sort system in `WorldWrite` replaces `ApplyOrder`:

1. The packet systems append in the order of the packets. The apply step runs once after them,
   before the AI and the pass (ATK-ORD-002, AIT-RFX-006). It does not sort. The hits of the
   commands of the tick are not in this list: the run of `CommandSettle` after each command
   applied them in `FixedPreUpdate`, in the order of the pushes and with no sort.
2. The drain and the writers in `DamageSet::Collect` append. The apply step in `WorldWrite`
   sorts this part by `(target_key, writer_key, sequence)` first (PHY-CMP-015). Each hit of
   this part has the tick of this apply step, so the tick is not a part of its key.

The sets `DamageSet::PacketFilter` and `DamageSet::Filter` stay. A plugin removes an entry there,
before each apply. This is the plugin point that AGENTS.md asks for.

For each entry the apply step does this:

- A hit applies through the one damage function of `mcrs_minecraft_engine_damage`. A crowd hit first
  subtracts the bodies that died earlier in the same crowd (DMG-CRW-002).
- The crowd hit carries its candidate list from the pass: the key and the passenger state of each
  body that the count of the pass counted. The apply keeps the keys of the bodies that died in the
  pass or in this apply. It subtracts each candidate that is in that set and has a lower order key.
  It reads no position, no box and no grid. Today it finds a dead body through its grid row.
- The pass builds the list from the state at the start of the tick (PHY-CMP-012). A body that is in
  the dying state at the start of the tick is a candidate of no body.
- A candidate list does not allocate in a steady tick. The pass appends the candidates to a buffer
  of its thread, and the entry holds a range of that buffer. The per-thread list `CrowdCandidates`
  holds the buffer until step 5, and the outbox holds it after. The drain copies each list into one
  buffer of the hit list, and `CrowdCount` holds the range. Each buffer keeps its capacity. The list
  can hold only the candidates with a lower order key, because the apply subtracts no other.
- The cost is computed, not measured. A candidate is a key of 16 bytes and one flag. In the pens
  scene a mob has 29 candidates, and the draw of PHY-PSH-007 step 3 selects a part of the mobs in
  each tick. Criterion 5 measures that scene.
- The knockback of a hit is computed when the hit applies, from the result of the hit. A
  rejected hit gives no knockback, a `NO_KNOCKBACK` damage type removes the direction, and a
  knockback builds on the earlier knockbacks of the same batch. So a knockback is a field of the
  hit entry, not an impulse that is queued before the hit applies. `Knockback` is a value type of
  `mcrs_minecraft_damage`: the strength and the yaw of the attack, and the position of the
  attacker. The default knockback moves the target away from that position (DMG-KB-001 step 2).
  The extra knockback uses the strength and the yaw (ATK-KB-002). The vanilla attack crate fills it.
- An accepted hit with a knockback sends a body request for a target with a body. For a player the
  hit report carries the knockback, and the attack crate sends the packet. The damage plugin does
  not write `Body`.

A body request is a request to the motion plugin: a knockback, or a value that a packet of the
client sets.

`apply_body_requests` has one order for each run, at each call point. It sorts its buffer by
`(target, order, index)` with an unstable sort, and then applies it. `index` is the position of
the request in the list, so the sort keeps the order of arrival without a stable sort. `target` is the `Entity`. It only puts
the requests of one target together, because a request changes only its target. So the system
reads no key, on the server and on the client. The ninth text sorted by the key of the target,
which a client entity does not have as a component. Each `Keyed` request comes before each
`Arrival` request of the same target. `Keyed`
requests sort by their writer key (PHY-CMP-015). `Arrival` requests keep the order of the list.
`apply_health_requests`,
`apply_player_requests` and the apply of the local requests of the client use the same tag and the
same sort function.

- `Arrival` is for a source that one serial system writes in the order of the game. Today these
  are the knockbacks of the packet hits and the receive systems of the client.
  The knockback of DMG-KB-001 step 3 halves the velocity, so two attackers must apply in the
  order of their packets, not in the order of their keys. The apply of the packet hits sends its
  knockbacks in the order of the hits.
- `Keyed` is for each other source: the knockbacks of the apply in `WorldWrite`, and a system of
  a host. Their writers have no order in the game, so the key gives it.
- The order of two targets changes no result, because a request changes only its target.
  PHY-CMP-015 allows this for a write that reads and changes only its target: such a write holds
  each input from another entity as a value, as a knockback holds the position of the attacker,
  and it can apply in each order across targets when the order on one target is kept. So the sort
  by `(target, order)` meets the rule.
- A hit is not such a write. The hits keep the full order of PHY-CMP-015, with the key of the
  target first: a crowd hit leaves out the deaths of lower keys of the same apply
  (DMG-CRW-002, DMG-DEV-001), and a reader sees the hit reports and the death events in that
  order. The text about the hits below states that sort.

The call points then need no rule of their own:

1. The call point of the packet phase drains what the systems sent after the last call point.
   That is a request of `Project` or of `DomainInput`, and then the knockbacks of the packet
   hits. The first kind is `Keyed`. It applies in key order, whatever order the schedule gave
   its writers. The knockbacks follow in the order of the packets.
2. The call point of `WorldWrite` drains `Keyed` requests and sorts them (PHY-CMP-015).
3. The call point of `CommandSettle` drains the requests of its command, in the order of the
   effect. It also drains a request that another system sent after the last call point. The
   order tag gives the order on one target, as at each other call point. The hits are not such
   requests: the run applies only the hits of commands (section "The effects of a command").
4. The one call point of the client applies the requests of its receive systems in the order in
   which they ran, as today.

The commands of a tick run in `FixedPreUpdate`, after `DimInboxDrain::After` and after the
dispatch of the inbound packets, in the order of their arrival. So the handler of an attack packet
of the same tick has already pushed its hit. That hit applies only in `DamageSet::PacketApply`,
after the commands. PHY-ORD-018 states this order: the commands of the clients that arrived in one
interval run before the other packets of that interval. So a command does not see the hits of the
attack packets of the same packet phase, also when the client sent the attack first.

The system computes a knockback against the velocity at that time, so a knockback builds on the
earlier knockbacks of the same run (DMG-KB-001). The list is empty after each run, except for a
request that waits for the body of its entity.

The plugin sets `DamageSet::PacketFilter` and `DamageSet::Filter` see only hits. A request has its
own filter point, before the set of each call point.

So `ApplyOrder` and `apply_entity_writes` go. `EntityWrites` becomes the message `BodyRequest`.

The outbox is one `Parallel<Vec<PassEntry>>`. A `PassEntry` is a crowd hit, an own hit of
DMG-ORD-002 (step, inside, fall, freezing), or a removal. It replaces `CrowdCandidates` and
`Expired`. Today the kernel records the step, inside and fall actions as `BlockAction`, and the
pass drops them, so only the crowd hit applies. The new variant carries these hits.

Today no entry of the pass targets another entity: a crowd hit targets its own writer. A row names
its entity through its key: the drain or the apply step looks up the `Entity` in `MobIndex`. Thus
`BodyGrid` has no type parameter.

### The effects of a command

Determination 11 is the rule: a command reads the world after the effects of each earlier command
of the same tick (DMG-ORD-004, CMD-DMG-005, CMD-KILL-006). The shape below is a proposal of the
author.

**The schedule.** `CommandSettle` is a schedule label of `mcrs_minecraft_engine_tick`, beside
`TickSet`. So an owner names it with no edge to a command crate.

- The handler of a command is a system, as today. It reads the world and puts its effects in the
  outbox of the command.
- After each handler the executor runs `settle`, as today. `settle` runs each effect of the
  outbox. An effect is a source like each other source: it pushes a hit through the push function,
  or it sends a request message. It writes no owned component.
- When the outbox had an effect, `settle` then runs `CommandSettle` one time. It names no damage
  type and checks no message. The executor holds `&mut World` as a seam, so it runs the schedule
  directly.
- Each owner adds its apply system to `CommandSettle`, in its public sets. It is the system of
  the call point of the packet phase. So each kind of request keeps one apply function, and each
  component keeps one owner. No owner has a public function over `&mut World`.
- The sets have the order of the packet phase: `DamageSet::PacketFilter`,
  the apply of the hits and `DamageSet::PacketReport`; `apply_early_body_requests`;
  `apply_player_requests`; `apply_attribute_edits`. Each owner states its edges in
  `CommandSettle` as it does in `FixedUpdate`. The set names are those of the packet phase,
  configured in a second schedule.
- The public enum `SettleSet` of `mcrs_minecraft_engine_tick` gives the order of the owners in
  `CommandSettle`. It has the variants `Hits`, `Report`, `Body`, `Player` and `Attributes`. The
  damage plugin puts its filter and its apply in `Hits`, and `DamageSet::PacketReport` in `Report`.
  The motion pass plugin puts `BodySet::PacketRequests` in `Body`, the player plugin puts the apply
  of the player requests in `Player`, and the attribute plugin puts `apply_attribute_edits` in
  `Attributes`. The
  tick crate has no plugin, so `DimensionPlugin` of `mcrs_minecraft_engine_world` sets up the
  schedule and chains the sets in this order.
- So the knockback of a hit of a command is a `BodyRequest` of the same run, and
  `apply_early_body_requests` applies it after the hit.
- The sync points of the schedule apply the deferred commands. So the `Dying` of a death exists
  before the next command.
- `CommandSettle` has no gate. A command acts in a frozen game, as a hit of a packet does.

**What a run drains.** A run of `CommandSettle` is a call point for the requests. It drains each
request message of the apply systems that it holds, also a request that another
system sent after the last call point. The rule "The order of a run" allows it: no source relies
on the call point that drains its request, and the sort of each request type keeps the order on
one target.

The hits are different. A command writes its hit to `CommandHits`, its own hit list, and the run
applies only that list and clears it. Each other hit stays in `PendingHits` for
`DamageSet::PacketApply` of the same tick (DMG-ORD-004). An attack packet of the same tick pushes its hit before the commands run, so
this rule keeps that hit at its apply point of ATK-ORD-002. The run does not sort the hits. It
applies them in the order of the pushes, as the run of the packet phase does.

**The result of a command.** A handler computes its result before its effect applies. `/damage`
calls the preview against the state that it reads. That state is current, because the run after
each earlier command is complete. So the result equals the outcome of the apply, unless a filter
of a host changes the hit (DMG-DEV-003).

**The plugin point.** The filter sets of each owner are in `CommandSettle`. A host that filters
adds its system to that schedule too. It sees the hit and the requests of one command before they
apply, one command at a time.

**The instances.** Each system of `CommandSettle` is one more instance of its function.

- Each apply system drains what it applies. `apply_command_hits` clears `CommandHits`. The apply
  of the body requests, the player requests and the attribute edits takes `ResMut<Messages<T>>`
  and drains it. No apply system of `CommandSettle` uses a `MessageReader`.
- State that lives longer than one run is in a resource: the buffer of the requests that wait for
  a body, and the cursor of a reader. A `Local` holds only scratch that each run clears.
- A reader of `Died` or `Damaged` that writes state which a command reads is also in
  `DamageSet::PacketReport` of `CommandSettle`. It then reads through its one cursor in a
  resource, as section "The report sets" states. `drop_inventory` is such a reader.
- A reader that only sends packets has no instance in `CommandSettle`. It reads the fact in
  `DamageSet::PacketReport` of `FixedUpdate`, later in the same tick.

**The entries of the players.** A selector reads each body from its components, so it reads the
result of a run at once. A player is the exception. `CommandTargets` holds a copy of the position,
the game mode and the alive state of each player, which `collect_targets` writes at the start of
the command pass (`pass.rs:296`). A selector reads a player from that copy
(`entity_view.rs:147`). `Worlds::teleport` and `Worlds::set_game_mode` write the copy by hand
(`worlds.rs:65`, `:80`). `Worlds::teleport` writes it only after the change succeeds.

- No effect writes the alive state of the copy. `settle` runs `CommandSettle` when the outbox of a
  command had an effect, and it names no damage type. After that run, `settle` reads the alive state of each player
  of its world again, from `Health`. `collect_targets` and this
  read call one function for the field. A selector then does not find a player that an earlier
  command killed.
- The position, the world and the game mode keep their writes by hand. A full collect is wrong
  here: it reads the `Transform` of the old world for a player that a `tp` sends to another
  world, and the old row for a player of another world. No component of this world holds the
  new values of these two.
- The copy is a second projection of facts that the components hold. The issue of question 26
  for the players of another world decides whether a selector reads a player of its own world
  from the components.

**The cost model.** A command is rare against the bodies of a tick.

- A command with no effect runs no schedule. Its cost is that of today.
- A command with an effect that queues no hit and no health request runs no schedule.
- A command that queues a hit or a health request pays one run of `CommandSettle` and one read of
  the alive state of each player of the world. Each system of the schedule has a run condition on its list, so the run pays the body of
  the systems of that effect and the fixed cost of the others.
- A tick with no command that queues a hit or a health request runs no system of `CommandSettle`. So the empty tick pays
  nothing.
- The cost is not measured. Commit 6 measures a function of 1,000 `damage` lines, and its pull
  request states the time. If such a function misses the budget of the tick, the result goes to
  the maintainer with the numbers.
- The call points of the packet phase and of `WorldWrite` stay as they are. The pass, the drain
  and the sort of `WorldWrite` do not change.

**Each effect.** The table lists each command effect of the workspace. "At once" means: the next
command of the same tick reads the result.

| Effect | Code of today | The twelfth text | This text |
|---|---|---|---|
| the hit of `damage`, and of `kill` on a living entity | waits in the hit list for the run of the packet phase (`damage.rs:31`) | the same | at once: the run after the command applies it |
| `kill` on an entity that is not living | at once: `settle` removes the entity (`kill.rs:24`) | the same | the same |
| `tp` of a player of the same world | at once: `teleport` in `settle` | at once: a placement request to a public apply function | at once: a placement request, which the run applies |
| `gamemode` of a player of the same world | at once: `set_game_mode` in `settle` | the same | the same |
| `tp` of a player of this world to another world | the entry holds the arrival at once, so a selector reads it; the components follow when the player leaves the world | the same | the same: question 26 |
| `attribute` with `base set` or `base reset` | an `AttributeEdit` that waits for the set `AttributeEdits` (`attribute.rs:98`) | the same | at once: the run applies the edit |
| `effect`, `data merge`, `tp` of an entity that is not a player | no such command | a request to a public apply function | at once: its first source sends a request or an edit, which the run applies |
| `summon` | a spawn request that waits for the spawn system (`summon.rs:279`) | the same | waits: question 26 |
| `fill` | a `BlockSetRequest` that waits for `WorldWrite` (`fill.rs:140`) | the same | waits: question 26 |
| `tp` and `gamemode` of a player of another world | an order by mail; the other world applies it when it drains its mail (`worlds.rs:64`, `:84`) | the same | waits: question 26 |
| a command whose source is in another world | a handoff to that world | the same | waits: question 26 |
| `forceload` | at once: the handler writes the resource | the same | the same |

The effects of `time`, `gamerule`, `weather`, `tick` and of the access commands write no component
of an entity. This text does not change them.

The spawn of `summon` uses the same schedule when its issue is done: each spawn system joins
`CommandSettle`. Two instances of a spawn system that read with a `MessageReader` spawn two times,
so a spawn request then has one reader that drains, as a request type has. The index of the keys
must hold the new mob before the next command.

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
- **At rest**: the spread scene with no `Steering`, measured after each body is at rest. It gives
  the cost of the tick in which nothing moves.
- **At rest, with input**: the spread scene, where each mob has a `Steering` whose input decayed
  below the threshold of PHY-INP-002. It is measured after each body is at rest. `think_mobs`
  runs with an AI that sets nothing, and the measured tick includes it. The bench takes
  `mcrs_minecraft_engine_mob_ai` as a dev-dependency, because the physics crate does not depend
  on the AI crate. Criterion 4 applies to this scene. Criterion 1 does not: its number is the
  evidence for open question 7.
- **Rebuild alone**: the rebuild of 100,000 rows, as a separate bench function.
- **Upkeep alone**: `own_body_grid` of today on the spread scene. It is the baseline of criterion 2.

Each mob has real attribute instances with modifiers of `gravity`, `scale` and `step_height`, so
the bench pays the cost of the attribute read. Today
`TestScene` builds `Living::of` with default values. The measured tick is the rebuild, the pass,
the drain and the apply step. It excludes the AI, which has its own bench. The scene "At rest,
with input" is the one exception. Its question is the cost of a world at rest, and the decay of the
AI is a part of that cost. Its AI sets nothing and the scene has no hit, so no commit of step 3 that
moves the AI or the count of the timers changes its golden. Commit 12 is not such a commit: the
fields of the
body turn join the hash there, and each scene gets a new golden. The reference machine is the
machine of the baseline row: Apple M4 Max. Each run reports 8 and 16 threads.

The criteria:

1. The median tick of each scene is at most 10 ms on 8 threads. A tick is 50 ms. The maintainer
   set this budget (resolved question 8).
2. On the spread scene, the rebuild costs no more than the upkeep that it replaces. The baseline
   is the bench "Upkeep alone" of step 1 of the migration.
3. A test with a counting allocator shows zero allocations in a steady tick of 10,000 mobs. A
   steady tick has the same set of occupied tiles as the tick before it.
4. After 200 ticks, the state of each scene is the same bit for bit on 1 thread and on 8 threads
   (RFD 2: the result does not depend on the count of threads).
5. The pens scene meets criterion 1 at commit 6, where each crowd hit carries its candidate list,
   and at commit 14, where each hit builds its gate. The pull request states the tick of that scene
   before and after each of the two commits. A miss goes to the maintainer with the numbers, before
   the commit merges.

### The state hash

The thread-count tests of step 1 hash the debug text of `MotionState`. That text has the
attribute copy, `Rest` and the last path, which the split removes or which are not truth. The
hash of step 3 has only the truth. The bodies are in the order of `EntityUuid`. Each `f32` and
`f64` goes in as its bits. The fields:

- `EntityUuid`;
- `Body`: position, velocity, each flag, the supporting block, the fall distance, the stuck
  multiplier;
- the input, the jump input and the mob speed. They are fields of `Living` at commit 1 and of
  `Steering` after commit 3. The wanted rotations are not in the hash: the AI makes them again in
  each step;
- `Gait`: the jump delay and the powder snow flag. From commit 12, also the two fields of the
  body turn: the stable head yaw and the stable count;
- `Orientation`: yaw, pitch, head yaw, body yaw;
- `NoGravity`, `Travel`, `Age`;
- `Health`, `HurtTimers` and `Dying`: each field, when the body has one.

`Rest`, `StepOutcome` and the attribute values are not in the hash. They are derived, or facts of
one step.

A commit of the kind `refactor` leaves each golden as it is. A commit that adds a field to the
hash, or that changes the type of one, is not a `refactor`; section "Migration" names each such
commit and its reason.

`Rest` changes no field of the hash: the pass writes no field of a body at rest, the rest test
has the fixed point of each field that the pass writes, and the AI decays `Steering` with or
without `Rest`. Thus step 8 deletes `Rest` with the goldens unchanged, and a golden that moves
there shows a defect of `Rest`.

Step 2 of the migration needs no change for the new rules. Step 1 needs two: the hash, and the
modifiers of the scenes. The `scale` modifier makes the body smaller, because a pig in a pen has
0.1 blocks of room. The baseline "Upkeep alone" of criterion 2 was measured on the old scene, and
step 2 deleted the upkeep. So the author measures it again at the commit of step 1 with the new
scene, and the pull request body has both numbers.

### Crates

This RFD adds no crate and cuts none.
The layers are those of AGENTS.md.

| Crate | Layer | Change |
|---|---|---|
| `mcrs_minecraft_motion_state` | 4 rules | `GaitState`, `MotionAttributes::of`; `MotionAttributes::field`, which replaced `motion_field` of `mcrs_minecraft_engine_mob_attributes`, with a dependency on `mcrs_minecraft_attribute_key`; `Age` with a private field, `Age::new`, `get()` and `advance()`; from commit 10 each value that an owned component holds has the suffix `State`; `Steering` gets the rotations; a new `bevy` feature, with an optional dependency on `bevy_ecs`, derives `Component` only on `Age` and on the command `Steering`; `Living` and `MotionRow::step_height` of a living type go. It depends on `mcrs_minecraft_entity_attribute` |
| `mcrs_minecraft_entity_tick` | 4 rules | `Moving`; `Rest` becomes `RestState`; the new `tick_entity`; `EntityState` goes; `turn_body` in commit 12 |
| `mcrs_minecraft_body_grid` | 4 rules | the rebuild function; `ColliderEnds` goes |
| `mcrs_minecraft_engine_entity_motion_state` | 5 engine | `MotionState`, `MobIntent`, `GridSlot` go; `MotionKind` goes in commit 14; `StepOutcome::stepped_at` and `is_of` go in commit 16; it holds the function `ticked` from commit 11, with its new conditions from commit 16; it keeps the open data: `StepOutcome`, `MotionHold`, the message `BodyRequest`, the system sets. It depends on `mcrs_minecraft_player_motion_state` from commit 11, for the `Teleport` value of a body request. Step 3b: the local requests |
| `mcrs_minecraft_engine_entity_motion` | 5 engine | the motion plugin, generic over its block source: the owned components of the motion with private fields, `spawn_body` with no key, `apply_body_requests`, the rebuild system, the pass as a private system for each side, with the body turn in the pass of the server only, the outbox with the candidate lists, the drain; the trait `BlockSource`; the upkeep and the public parameter `MotionStep` go. `Crowding` becomes a resource, and `MotionTick` of the client moves in. New dependencies: `mcrs_minecraft_engine_damage` in commit 5, for `Dying` (a dev-dependency today); `mcrs_minecraft_engine_mob_attributes` in commit 10, for `Attributes`; `mcrs_minecraft_engine_tick` in commit 11, for `BirthClock`; `mcrs_minecraft_entity_visual` in commit 11, for `ClientEntity`, until the issue "client entity ids" closes; `mcrs_minecraft_entity` in commit 12, for the head yaw limit of the entity type; `mcrs_minecraft_entity_type_key` in commit 14, for the function from an entity type to its motion row. Step 3b: `PlayerGait`, the local step and `apply_local_requests` in a plugin that only a client adds, and a dependency on `mcrs_minecraft_player_tick`, on `mcrs_minecraft_player_motion_state` and on `mcrs_minecraft_game_mode` |
| `mcrs_minecraft_engine_physics` | 5 engine | the plugins, the bench; the block source of the server, over `WorldView`; the one source of the resource `Crowding`. Today it has no edge to `mcrs_minecraft_engine_mob_attributes`: `mob_body` reads the field of an attribute through `MotionAttributes::field`. It depends on `mcrs_minecraft_engine_mob_attributes` from commit 9: `spawn_mob_entities` calls `spawn_attributes` |
| `mcrs_minecraft_engine_damage` | 5 engine | the write queue and the apply step; `ApplyOrder` goes |
| `mcrs_minecraft_engine_mob` | 5 engine | `apply_entity_writes` goes; `EntityWrites` moves out; `MobChanges` becomes the messages `MobSpawned` and `MobSwung`; `Mob::kind` and `Mob::uuid` go in commit 11b; `MobIndex` stays, and reads `EntityUuid` from commit 11b. The spawn bundle of a mob holds `EntityUuid` from commit 11 |
| `mcrs_minecraft_entity_type_key` | 4 data | a new `bevy` feature derives `Component` on `EntityType` |
| `mcrs_minecraft_static_registry`, `tools/mcrs_minecraft_keys_generator` | 4 data, tools | `static_registry!` and `static_registry_core!` put a list of attributes on the enum; the generator writes the derive of `EntityType` |
| `mcrs_minecraft_entity_key` | 4 data | `RequestOrder` and the one sort function of the requests, beside `WriterKey`, with the first keyed source |
| `mcrs_minecraft_damage`, `mcrs_minecraft_engine_damage` | 4, 5 | `Knockback` and the knockback function move to the rules crate; `Vitals` becomes the values `HealthState`, `HurtTimersState` and `DyingState` with no `Component` derive, and `HitRecord` becomes `HitRecordState`; the engine crate has the owned components `Health`, `HurtTimers`, `Dying` and `HitRecord`; `Defence` splits into `HitGate` and `Defence` with no `Component` derive; `hurt` and `preview` take the gate and a closure for the defence; `max_health`; the damage plugin owns these components, `spawn_health`, the health requests, the immunity table, the parameter `Defences`, the set `DamageSet::Clamp` and `clamp_health`; the one push function of the hit list, with the buffer of the candidate lists; one function for each of the three counters; `count_timers` runs before the AI, in `DamageSet::Count`, for an entity that is not a player, and skips a held entity; `count_player_timers` runs in `DamageSet::PlayerCount`, after `DamageSet::Report`, inside `GameTickSystems`; `Damaged` and `Died` stay, and `Died` keeps `position`, which the apply takes from the hit entry; the push function takes the position of the target. The engine crate has a request plugin for the client. It depends on `mcrs_minecraft_engine_mob_attributes`, on `mcrs_minecraft_entity_type_key` and on `mcrs_minecraft_game_mode` |
| `mcrs_minecraft_engine_player_state` | 5 engine | the player motion plugin: the movement systems of `mcrs_minecraft_engine_player` with `ClientOnGround`, the player requests, private mutators of `TeleportSync` (`TeleportState` of today) and `PlayerSprinting`; `abilities` and `client_on_ground.rs` go; `OwnAttributesSet` stays; it depends on `mcrs_minecraft_engine_damage` |
| `mcrs_minecraft_engine_player`, `_engine_player_death`, `_engine_player_flow`, `mcrs_minecraft_engine_edge`, `mcrs_minecraft_vanilla_respawn`, `mcrs_minecraft_vanilla_attributes` | 5, 6 | `movement.rs` moves out; `mcrs_minecraft_engine_player` puts `OwnAttributesSet` after `AttributeEdits`; `mcrs_minecraft_vanilla_attributes` puts `AttributeSources` before `AttributeEdits` and loses its edge to `OwnAttributesSet`; `PlayerAttributesPlugin` goes; `send_health` runs after `DamageSet::Clamp`; `respawn_players` runs after `DamageSet::PlayerCount`; they send player requests and health requests, read `Health`, `HurtTimers` and `Dying`, and build the abilities packet from `Abilities`. `mcrs_minecraft_engine_player` takes a dependency on `mcrs_minecraft_engine_mob_attributes` |
| `mcrs_minecraft_game_mode` | 4 data | the function of the flying flag, beside `Abilities` |
| `mcrs_minecraft_player_motion_state`, `mcrs_minecraft_player_tick` | 4 rules | `MoveRules` is a value type of `mcrs_minecraft_player_motion_state`, a command under its `bevy` feature, and a field of `PlayerInput`. Commit 11: `apply_teleport` takes the body and the rotation as two borrows. Commit 10: the two speeds become fields of `PlayerState`. Step 3b: `PlayerGaitState` and the command `LocalInput`; `PlayerState` gets the name `PlayerMoving` and is the key, the body and the gait; the attributes, the speeds, the effects, the flight rules and the item use are the new value `PlayerStats` |
| `mcrs_minecraft_move_predict` | 4 rules | commit 10: `Change::Attributes` holds the three speeds. Step 3b: a candidate holds a `PlayerStats` beside its state, and a change of the attributes, the effects or the flight rules acts on it |
| `mcrs_minecraft_client_local_player` | 5 engine | its packet observers send attribute edits. Step 3b: the input plugin, the one writer of `LocalInput`, with the look message and the pending turn; `walk` goes; the capture system is the one writer of `PreviousPosition`; `give_sprint_modifier` compares `sprint0` of the gait with the modifier in the instance; it sends body requests and local requests |
| `mcrs_minecraft_client`, `mcrs_minecraft_client_entity_view` | 8 app | step 3b: `apply_mouse_look` sends the turn of a frame and writes no rotation; the third-person view reads the pose of `PlayerGait` |
| `mcrs_minecraft_client_control`, `mcrs_minecraft_client_dev` | 8 app | step 3b: `look` sends a facing and `fly_scripted` sends a turn, through the look message; neither writes a rotation. The developer tool sends a local request for the flight state |
| `mcrs_minecraft_mob_control` | 4 rules | `MobControl` loses `BodyRotation` in commit 12 and `LookDefaults` in commit 15. Commit 12: the body turn moves to `turn_body` of `mcrs_minecraft_entity_tick`, `limit_to` moves to `mcrs_minecraft_trig`, and `BodyFlags::MOB_PASSENGER` goes |
| `mcrs_minecraft_engine_mob_ai` | 5 engine | writes `Steering`; reads `AttributeInstances`, and the look defaults from the entity type; its body turn goes to the pass; `AiBody` becomes the private `AiMemory`; `AiDriver` keeps one field |
| `mcrs_minecraft_engine_mob_attributes` | 5 engine | the attribute plugin owns `Attributes`; `MobAttributes`, `project_motion` and `mob_defence.rs` go; `motion_field` already went to `MotionAttributes::field` of `mcrs_minecraft_motion_state`; it registers the required component of `Player`, with a dependency on `mcrs_minecraft_engine_entity`; the edit kinds "clear each modifier" and "reset to the bases"; a request plugin for the client; `AttributeEdits` names no consumer set; the dependency on `mcrs_minecraft_engine_player_state` goes in commit 9, and the dependency on `mcrs_minecraft_engine_mob` goes in commit 14 |
| `mcrs_minecraft_entity_visual`, `mcrs_minecraft_engine_entity_visual` | 4, 5 | the `Age` of the visual crate goes, and both crates depend on `mcrs_minecraft_motion_state` from commit 11; `ticked` leaves the engine crate for `mcrs_minecraft_engine_entity_motion_state` in commit 11; the visual tick is the one writer of `Age` on the client; `tick_entities` and the pass of the client are in one set with `run_world_ticks` |
| `mcrs_minecraft_entity_visual_frame`, `mcrs_minecraft_entity_view`, `mcrs_minecraft_client_entity_view`, `mcrs_minecraft_client_scene_capture` | 4, 7, 8 | each reads `Age` of `mcrs_minecraft_motion_state`, with a dependency on that crate from commit 11; `mcrs_minecraft_client_entity_view` reads `ticked` of `mcrs_minecraft_engine_entity_motion_state`; the scene capture makes a value with `Age::new` |
| `mcrs_minecraft_gui_hud`, `mcrs_minecraft_gui_slots` | 8 app | three run conditions read `Changed<Attributes>` |
| `mcrs_minecraft_vanilla_command` | 6 vanilla | the preview of `/damage` calls `Defences`, and its hit goes through the push function of the hit list, with the position of the target. Each effect that writes an owned component pushes a hit or sends a request, and writes no component |
| `mcrs_minecraft_engine_tick` | 5 engine | the schedule label `CommandSettle` and the set `SettleSet`, beside `TickSet`; no plugin: `DimensionPlugin` of `mcrs_minecraft_engine_world` sets up the schedule |
| `mcrs_minecraft_command_engine`, `mcrs_minecraft_command_effects` | 5 engine | `settle` runs `CommandSettle` after a command with an effect, and then reads the alive state of the players of its world again. `mcrs_minecraft_command_engine` gets an edge to `mcrs_minecraft_engine_tick`, which is in the same layer |
| `mcrs_minecraft_client_camera` | 8 app | step 3b: reads `sprint0` of `PlayerGait`, and `Orientation` with the pending turn |
| `lints/` (`mcrs_lint`) | tools | the lint `component-owner` and its list |
| `mcrs_minecraft_client_player`, `mcrs_minecraft_client_world` | 5 engine | `motion_attributes` goes; they send health requests and attribute edits, and add the request plugin of each of the two owner crates. Step 3b: `LocalMotion`, `Sprint` and `write_motion_inputs` go; the packet observers send body requests and local requests |
| `mcrs_minecraft_engine_entity_motion_replication` | 5 engine | reads the split components and `EntityType`; `publish_motion` keeps its run condition `has_motion_work` and reads the bounce of each mover from `StepOutcome`; the announce of a spawn reads the components; it is the one source of `MotionHold`; it puts `MobPublish` after `AttributeEdits` and after `DamageSet::Clamp`, and keeps its edge `OwnAttributesSet.before(MobPublish)` |
| `mcrs_minecraft_client_entity` | 5 engine | its receive systems read the pending body, send body requests of the absolute and the relative kinds, and write `OrbTarget` and `OrbTurn`; `step_orb_turns` turns the visual `Motion`; `step_simulated_entities` goes in commit 11, and `MotionTick` moves into the motion crate; from commit 16 `burn_fuses` and `remove_spent_entities` read `ticked`; the block source of the client, which gives `None` with no column store or no tables; the gate "the client steps this type" stays its own function |
| `mcrs_minecraft_vanilla_falling_block`, `_item_entity`, `_player_attack`, `_command_set`, `_death` | 6 vanilla | read the split components and `EntityType`; a spawner of a body inserts `EntityType`; knockback is a field of the hit entry; the attack crate keeps the packet of a player knockback |

## Migration

The migration starts after the cut of the cells merges. Each step is one commit that builds and
passes its tests. A step deletes the types it names.

1. **Baseline.** Add the bench scenes, the allocation test and the thread-count test to
   today's code. Record the numbers in the pull request body. Deletes nothing.
2. **Rebuild the grid.** Add the rebuild system at the start of `Simulate`. Deletes
   `own_body_grid`, `GridOwner`, `PartWork`, `TileWork`, `TileEdits`, `TileBatch`, `Departure`,
   `Arrival`, `SlotChange`, `Regrids`, `stepped_since`, `leave_grid`, `GridSlot` and
   `ColliderEnds`. `movers_pending` and `step_effects_pending` test only their queues. The dead row
   of the damage apply comes from the grid. Today `GridSlot` selects `drift`. A body with no
   living part has no row, so after this step the pass selects `drift` when the body has no
   living part and no `MobIntent`. After step 3, the test is only the living part.
3. **Split `MotionState` by owner.** The same-tick AI change is on `main` (#1290). Steps 1
   to 3 are one pull request, as the maintainer ruled and confirmed. The commits of step 3 are in
   this order. Each one builds and passes its tests. A commit that changes a result or the hash is a
   `fix`, and its message names the rule. The file counts are estimates. Commit 11b has a letter so
   that the later commits keep their numbers.

   | # | Kind | Change | Files | Goldens |
   |---|---|---|---|---|
   | 1 | `test` | the hash of section "The state hash"; the scenes put their modifiers on `gravity`, `scale` and `step_height`; the scenes "At rest" and "At rest, with input" | 3 | new: hash function and scene |
   | 2 | `fix` | spawn gives each movement attribute the base of the entity type; a table test for the types of PHY-STP-001 and the `jump_strength` row of PHY-ATT-001 | 3 | the same: the scenes have only pigs, whose bases are the defaults |
   | 3 | `fix` | the driver owns `Steering`: it decays, then sets (PHY-ORD-002 step 4). The pass reads it and keeps no copy. `Living.input`, `Living.steering` and the steering of `MobIntent` go | 12 | the same: `TestScene::steer` sets the input in each tick, as the pass did |
   | 4 | `refactor` | `Knockback` and the knockback function move to `mcrs_minecraft_damage` | 5 | the same |
   | 5 | `fix` | `Vitals` splits into the owned components `Health`, `HurtTimers` and `Dying` of the damage plugin, which inserts and removes `Dying` in both directions; the health requests, with a stable sort by the target; one function for each counter; `count_timers` runs before the AI, in `DamageSet::Count`, for an entity that is not a player and skips a held entity; `count_player_timers` runs in `DamageSet::PlayerCount`, after the apply of `WorldWrite`, also in a frozen tick (DMG-ORD-001, DMG-DTH-003, DMG-PLR-002, CMD-TICK-012). `mcrs_minecraft_engine_player_state` reads the split components. `HitRecord` gets the same shape. Deletes `Vitals` and `track_inserted_vitals`. `spawn_health` takes the initial values, and persistence passes the values of the save; a health request is a reset or a set. A test of the initial values for the work list, and a test of a player that counts in a frozen tick | 34 | the same: the scenes run no AI and hit no player, and `count_timers` stays before the pass |
   | 6 | `fix` | the dying state: no input, the travel step of a walker with gravity, no step at a death time of 20; the removals are sorted by key (PHY-DEV-016, PHY-ORD-019 step 1). The specification has PHY-DEV-016 from its own commit on this branch, which is before this commit. The one push function of the hit list, which takes the position of the target; `Died::position` comes from the hit entry. A crowd hit carries its candidate list, a body that is dying at the start of the tick is no candidate, and the apply reads no position for the crowd count (DMG-CRW-002). The schedule `CommandSettle`: `settle` runs it after a command with an effect and reads the alive state of the player entries again; the damage plugin puts its filter set, the apply of the hits, and its report set in it. So a hit of a command applies before the next command (determination 11, DMG-ORD-004, CMD-DMG-005). A test runs the six commands of CMD-DMG-005 in one tick, and a test kills a player and then selects it. The time of a function of 1,000 `damage` lines. The first bench of criterion 5 | 12 | new for the pens scene, which has deaths |
   | 7 | `fix` | the player motion plugin in `mcrs_minecraft_engine_player_state` owns the teleport state, the sprint state and the position of a player; `TeleportState` gets the name `TeleportSync`; player requests for a placement and a sprint stop, with the same order tag. The end of a spawn search becomes a placement request, which now starts a teleport and sends its packet; a test shows it, and a test shows that a respawn of the same tick wins. `apply_player_requests` is also a system of `CommandSettle`, and the effect of `tp` sends a placement request; a test shows that a command after a `tp` reads the new position. `movement.rs` moves in with `ClientOnGround`. Deletes `abilities` of `game_mode.rs`, `client_on_ground.rs` and the dead `Velocity` borrow of the attack crate | 22 | the same |
   | 8 | `fix` | body requests: `EntityWrites` moves to `mcrs_minecraft_engine_entity_motion_state`; it is the message `BodyRequest`; `apply_body_requests` at its two places and in `CommandSettle`, each a public set; the order tag and the sort of commit 5; `retain_requests`; the apply removes no request; `Movers` is cleared and sorted with no gate. Deletes `apply_entity_writes`. A test of a knockback in a frozen tick | 12 | the same: the scenes have no request |
   | 9 | `refactor` | the attribute plugin owns `Attributes` on both sides, and a server mob holds it; each other source sends an `AttributeEdit`; `AttributeSources` runs before `AttributeEdits`, so an edit acts in the tick of its source, as today. `AttributeEdits` names no consumer: the replication crate puts `MobPublish` after it, and `mcrs_minecraft_engine_player` puts `OwnAttributesSet` after it. That set stays in `mcrs_minecraft_engine_player_state`, the replication crate keeps its edge before `MobPublish`, `mcrs_minecraft_vanilla_attributes` loses its edge to the set, and the attribute crate loses its dependency on `mcrs_minecraft_engine_player_state`. The attribute plugin registers the required component of `Player`; the edit kinds for the respawn and the login of the client; the interface reads `Changed<Attributes>`. Deletes `MobAttributes`, `PlayerAttributesPlugin`, the second branch of `apply_attribute_edits` and the dirty mask | 36 | the same |
   | 10 | `fix` | the kernel takes borrows: `Gait`, `Moving`, the new `tick_entity`, `MotionAttributes::of`. `EntityState` holds the new parts as fields. The walking speed and the sneaking speed leave `MotionAttributes`, and `Change::Attributes` of the prediction log holds the three speeds (PHY-ATT-001); a test of a replay over a change of each speed. Deletes `Living`, the attribute copy, `project_motion`, `motion_attributes` of the client and `MotionRow::step_height` of a living type | 48 | the same |
   | 11 | `refactor` | each part of `EntityState` becomes an owned component of the motion plugin, with `spawn_body`; one `Age` with a private field, which each side takes with its own access; `ticked` moves to `mcrs_minecraft_engine_entity_motion_state`, with its body of today, and leaves `mcrs_minecraft_engine_entity_visual`; `StepOutcome` keeps its fields, gains `path`, and gets no position after the step. `Age` saturates. `spawn_body` takes no key and inserts no `Age`: each spawner of a body on the server inserts `EntityUuid`, and the spawn of a mob inserts `Mob` after the body, and the pass of the client reads `ClientEntity::uuid`. The pass is a private system of the motion crate for each side, generic over `BlockSource`, a visitor, with one block source of the server and one of the client. `Died` keeps `position`. Deletes `MotionState`, `EntityState`, `MobIntent`, `apply_intent`, `steer`, `MotionStep` and `step_simulated_entities`, with each `bypass_change_detection` and `set_changed` pair on `MotionState`. The receive systems of the client read the pending body (`PendingBodies`, `pending_body`), send body requests of the absolute and the relative kinds, and write `OrbTarget`, which holds only the position, and `OrbTurn`, which holds the rotation. `Steering.wanted` holds the wanted `OrientationState`. The pass of the client gives the kernel the visual `Age` minus 1, or minus 2 for an orb. `count_timers` keeps its gate. The copy of the state in `MobChanges` holds the new parts as values | 72 | the same |
   | 11b | `refactor` | the component `EntityType`, set at the spawn of a mob and as a required component of `Player`; `static_registry!` puts attributes on the enum, and the generator writes the derive. Each reader of `Mob::kind` reads `EntityType`, and each reader of `Mob::uuid` reads `EntityUuid`. The spawner admits no mob whose type has no type data. Each spawner of a body on the server calls `spawn_server_body`, which takes the key and the type (question 29). Deletes `Mob::kind` and `Mob::uuid` | 22 | the same |
   | 12 | `fix` | the body turn is a step of the pass (GOAL-CTL-006). Deletes `BodyRotation` of `MobControl` | 6 | new for each scene: two fields of `Gait` join the hash |
   | 13 | `feat` | `MoveRules` of a player, with a test in a crate outside its owner (#1295) | 8 | the same |
   | 14 | `fix` | `HitGate` and `Defence` are values that `Defences` builds at each hit, in two stages; the gate of a player reads only `PlayerGameMode`; the immunity table by entity type; `/damage` calls the same builder and the push function of the hit list; `apply_attribute_edits` is also a system of `CommandSettle`, and a test shows that `attribute get` reads a base that `attribute base set` wrote in the same tick; one `max_health`, and `clamp_health` in `DamageSet::Clamp`, before `MobPublish` (DMG-RED-001, DMG-ATT-001, DMG-ATT-003). `player_max_health` stays as the fallback for a player without `Attributes`, because only `MobAttributesPlugin` inserts them. `HurtState` groups the three values that `hurt` takes. The motion row comes from one function of the entity type, with no side; the expiry test of the pass does not apply the lifetime to an item of the server; each spawner of a body on the server inserts the type. The replication crate puts `MobPublish` after `DamageSet::Clamp`. The attribute crate loses its dependency on the mob crate. Deletes `MotionKind`, `refresh_defence`, `fill_player_invulnerability`, `mob_health` and `max_health` of the player flow crate. The second bench of criterion 5 | 60 | the same: a pig has no armor and no immunity, no scene changes a max health, and the function gives the row that the component held |
   | 15 | `fix` | `AiBody` becomes the private state of the AI, which reads the tick of the hit record; `AiDriver` keeps one field; `think_mobs` reads the look defaults from the entity type. Each writer of a hit stamps the hit record with `GameTime`: a hit of a packet or a command with the last tick, a hit in the tick with the current tick. Deletes `hit_tick`, the seed and the stamp of `AiDriver`, the type copies of `AiBody`, the `LookDefaults` of `MobControl`, and each second copy of the panic state and of "no AI" | 12 | the same: the scenes run no AI |
   | 16 | `fix` | `MobChanges` becomes the messages `MobSpawned` and `MobSwung`, and the announce of a spawn reads the components. The hold is a test of the pass. The pass of the client reads `Ref<Age>` and computes its step test with `ticked` of `mcrs_minecraft_engine_entity_motion_state`; it and `tick_entities` are in one set with `run_world_ticks`, and its two resource conditions become an early return. A test shows that a body of the client steps one time for each visual tick, and not in a run in which the world does not tick. `ticked` is the one step test of both sides: it reads the change of `Age` and the bit `stepped`, which `Age::advance` sets and `Age::new` clears, each reader of `is_of` reads it, and `publish_motion` keeps `has_motion_work`: the pass puts each body whose step bounces in `Movers`. A test shows that a body that a spawner inserts with an `Age` above 0 gives a false `ticked` until its first step. Deletes `StepOutcome::stepped_at`, `is_of`, the copy of the state at the spawn and `hold_entities_that_do_not_step`, and drops the extra age lag of an experience orb in the pass of the client. A test of a mob that moves in the tick of its spawn | 12 | the same: the hash has no packet, and no scene has a client |

   Commit 11 is not a `refactor` for the client when a packet then acts at another time than today.
   The implementer checks it, and cuts the client part into a `fix` commit if it does. Commit 9 is a
   `refactor` only with the order of its two sets; with another order it is a `fix` with a test.
   Commit 11 turns each write of a packet observer into a request, which acts at the call point
   after the observers. A later observer of the same frame that reads the body does not see it.
   The implementer lists each such read. A read that feeds a body request becomes a relative
   kind. A read that feeds another component is a change of timing, and it is in the `fix` commit.
   `LocalMotion` and the components of the local player of the client (`walk.rs`, `input.rs:287`,
   `dev_flight.rs:27`, `local_player_plugin.rs`) are not in this pull request. Step 3b has them. The
   pull request body has the bench of the split. Commits 9 and 16 change crates of the client and of
   the interface. So the pull request needs a run of the client before it is done. The review bot
   skips a pull request of more than 100 files. The maintainer merges this one by hand.
   **3b. The local player of the client.** A pull request of its own, after step 3. The local player
   gets `Body`, `Orientation` and `PlayerGait` of the motion plugin. The kernel input `PlayerState`
   gets the name `PlayerMoving`. The
   input plugin of `mcrs_minecraft_client_local_player` is the one writer of the command
   `LocalInput`, and the local step is a private system of the motion crate over the block source
   of the client. Each other source sends a body request, a local request or a look message.
   Deletes `LocalMotion`, `Sprint`, `walk`, `write_motion_inputs`, the `Velocity` of the local
   player, the write of the received pose into the `SyncedData` of the local player and each write
   of a rotation outside the motion plugin. The change needs a run of the client before it is done.
4. **One step path.** Deletes `Drifting` and `drift`.
5. **One write queue.** Add the outbox, the drain and the knockback field of the hit entry. The
   body requests of step 3 stay as they are. Deletes `CrowdCandidates`,
   `CrowdCandidate`, `Expired`, `Expiry`, `collect_step_effects` and `ApplyOrder`.
   `MoverQueues`, `collect_movers` and `MobIndex` stay.
6. **One position component.** This step comes directly after step 3b, before step 4. It gives every
   entity one position, players included, as its own change. It deletes each copy of a position that
   steps 3 and 3b leave:
   - `Transform::translation` of a player of the server and of the local player of the client. The
     type guard of the owner then covers the position.
   - The position in the visual `Motion` of each entity that the pass of the client steps, with
     `project_simulated_positions`, which copies it from the body.
   - `Dropped::pos` of an item stack.
   - `Transform::rotation` of the local player of the client. `Orientation` holds the
     rotation from step 3b, and the copy system of that step goes.
   - `PreviousPosition` of the local player. It and `StepOutcome::start` are one fact: the position
     at the start of the last step. The local step writes `StepOutcome` for the local player, as the
     pass does for a mob, and a frame reads `start`. The step runs after each apply of a request, so
     `start` holds the position of a teleport, and no frame interpolates over it.

   The issue of this step lists the readers of each copy.
7. **Players in the grid.** The rebuild writes a row for each player. Deletes nothing. A test shows
   that a player pushes a mob on the server.
8. **The section cache and `Rest`.** Run the bench without `SectionCache`. If the criteria hold,
   delete `SectionCache` and `CachedSection`. Run the spread bench and the scenes "At rest" and "At
   rest, with input" without `Rest`. Add the memory to the numbers: `Rest` holds a second
   `BodyState` in
   two of its variants. Computed from the fields, a `BodyState` is about 104 bytes, so `Rest` costs
   about
   11 MB for 100,000 bodies. The pull request states the measured size. Unless `Rest` gives a gain
   above the noise in one of the three scenes, delete it. If the criteria do not hold, the result
   goes to the maintainer.
9. **The document.** Delete `docs/physics-architecture.md` and fix the 19 tracked files that link
   to it. Open one issue for each open item of its section 15 that is still open, and one issue
   for each of sections 7.4, 7.5 and 8, and one for the colliders of the follow-up work. Move this
   RFD to committed, and update the site page of the
   parallel tick.

Step 1 comes first, and step 9 comes last. Step 6 comes directly after step 3b. The other steps keep
the order of their numbers.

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
| 6 Data layout, 6.9 a kind from a plugin | replaced by sections "State" and "Components and owners" |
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
- PHY-CMP-015 loses the text about cells and late writes from another cell. The write tick goes
  from the sort key of the hits of one apply step. A body request with the tag `Arrival` applies
  in the order of arrival (ATK-ORD-004), after each keyed request of the same target.
- `entity-damage.md` states that the counts of the timers stop for an entity that does not tick.
- Done: PHY-ORD-018 states that the commands of the clients of one interval run before its other
  packets, in the order of arrival. This RFD runs them so.
- Done: PHY-CMP-015 allows each order across targets for a write that reads and changes only its
  target. The hits keep the full order.
- PHY-CMP-021 loses the text about the copy of each cell and the alternative that reads each
  player in each cell.
- Done: the specification states PHY-DEV-016, "A dead body falls", and one `NoGravity` flag as in
  the game (PHY-ATT-002). PHY-ATT-002, PHY-ORD-019 and DMG-DTH-004 name the deviation. That edit is
  a commit of its own on this branch, and it is before commit 6 of step 3.
- DMG-DTH-003, DMG-CRW-002 and POSE-CLI-001 already state the rules that this text uses for the
  death time, the crowd count and the pose of the local player. DMG-PLR-002 and CMD-TICK-012 state
  the two parts of the tick of a player and its counters in a frozen game.
- Done: DMG-PLR-002 states the 9 and the 11 ticks between two full hits of different parts, as the
  game. ATK-DEV-007 records the one deviation: a hit of another entity on a player applies before
  the decrease of the damage cooldown of that tick.
- Done: DMG-DTH-002 states the death position as the position of the entity when the hit that
  kills it applies, and states that the death event holds this position. `Died` keeps its field
  `position`. The eleventh text read the rule as "no position field", which was wrong. This text
  changes one sentence of the rule so that it names the field.
- Done: DMG-DEV-005 goes. DMG-ORD-004, CMD-DMG-003, CMD-DMG-005 and CMD-KILL-006 state that the
  hit of a command applies before the next command, as in the game (determination 11). The two
  observations of the deviation are experiments of CMD-DMG-005.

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
- **A `hover` output of the flying move control, apart from `NoGravity`.** A flag of a command
  then lasts on a `parrot`. But a save and `/data get` differ from the game, a world of the game
  loads with a wrong flag for a `parrot` saved in flight, and a dead body of the flier category
  still does not fall. The maintainer ruled for the one flag of the game.
- **A dead body as in the game.** It needs no deviation. The maintainer ruled that a dead body
  falls.
- **One writer in each phase.** The first text of this amendment let two systems write `Body`,
  `Steering`, `Orientation` and `NoGravity` in different phases. The maintainer rejected it: the
  owner of a value is then a fact of the schedule, not of the type.
- **The pass keeps a copy of the input and takes the command after a write.** It needs change
  detection as a signal and a rule that sets a small input to 0, so that `Rest` changes no
  result. The AI as the owner of the input needs neither.
- **Exactly one system writes each component.** The second text had it. A request then waits for
  the pass, and either a reader sees an old value, or each reader calls a function that applies
  the waiting requests. With that function a plain `Query<&Body>` is wrong with no error, and
  the replication and the knockback of a player were wrong in that text. The maintainer ruled
  for one owner with a fixed set of systems.
- **The hurt time and the death time as end ticks or as start ages.** No system then counts down.
  But the
  damage plugin must read the age of the motion plugin, which makes a cycle of crates, and a player
  needs a tick count of its own. The split gives the same result with a count: a reader of the
  health gets no change from a timer. An end tick on the clock of the game, as in
  `AttackCounter`, has no cycle. But it goes on for a body that does not tick, and the save keeps
  counts.
- **A stored `Defence` with one owner.** It is a projection of the attributes, the registries and
  the game mode, with a refresh path for each. The two stages read the attributes only for an
  accepted hit, and the cooldown bounds the accepted hits of one entity. Criterion 5 measures it.
- **`Invulnerable` in commit 14.** It has no source today. It comes with the first source.
- **`LocalMotion` with the whole `PlayerState`.** The seventh text kept it. The component then holds
  copies of the key, the attributes, the effects and the flight rules, and a system must keep them
  current.
- **A stored `Sprint` projection.** Its two readers of `Changed<Sprint>` were the system that sends
  the sprint modifier and the system that keeps the copies current. The first compares the gait
  with the modifier in the instance. The second goes.
- **A `Local` in `give_sprint_modifier` with the value that it sent last.** The ninth text had it.
  It is a copy of a fact that the instance holds, and it is wrong after a packet of the server
  replaces the modifiers.
- **A wanted rotation that follows a change of `Orientation`.** Change detection cannot
  tell the write of the step from the write of a request, so each second step loses the turn of
  the mouse. The pending turn needs no detection.
- **The position after the step in `StepOutcome`.** It is a copy of `Body` for the damage apply.
  DMG-CRW-002 gives the apply the candidate list.
- **A `MotionKind` for each body.** It is a projection of the entity type, and no measurement asks
  for it.
- **The copy of `Mob::kind` and `Mob::uuid` beside `EntityType` and `EntityUuid`.** Two fields for
  one fact, in a crate that the damage crate cannot name.
- **One count system for each entity before the AI.** A hit of the pass then gives a player the
  removal in `D + 20`, against DMG-DTH-003.
- **One count system for the three counters of a player.** DMG-PLR-002 puts the own hits of the
  server part between the decrease of the damage cooldown and the base entity tick.
- **A public function `step_player` that takes a mutable `Body`.** The eighth text had it,
  with `PlayerGait` in the local player crate. The kernel then runs outside the owner of the body,
  and `Body` has two writer crates.
- **The whole body as a body request after the step.** The body is copied one more time in each
  tick, and the kernel still runs outside the owner.
- **`OwnAttributesSet` moves to `mcrs_minecraft_engine_player`.** The ninth text had it, with the
  edge before `MobPublish` in the plugin group of the server. A host of layer 5 without that group
  loses the order. The cycle came from the edge of the attribute crate, which commit 9 removes.
- **Public system parameters `MotionStep` and `LocalStep`, which a system of the side calls.** The
  ninth text had them. Each system of another crate can then run a step at a wrong place of the
  schedule. A trait for the block source keeps each step a private system of the owner.
- **An absolute request replaces the earlier request of its kind.** The ninth text had it. It
  gives a bound of one request for each kind, and it loses a relative write between two absolute
  ones. The wait of one tick already bounds the list.
- **A key in `spawn_body`, and `EntityUuid` on a client entity in this RFD.** `ClientEntity::uuid`
  holds the key of a client entity, so the component is a second copy while that field exists.
  The follow-up issue "client entity ids" adds the component and deletes the field in one change.
- **A generic wrapper: `Motion<T>` and `Vital<T>`.** The tenth text had both. The maintainer ruled
  them out: one plain type for each component gives the same guard, and a query names the fact.
- **`Died` with no position.** The eleventh text had it. A reader then takes the position from the
  target, which is right only in a report set directly after the apply. The position of a death
  is a fact of one instant, so the message holds it.
- **The damage apply reads the position of the target.** The body is a type of a crate above the
  damage crate. The hit entry holds the position, and the caller of the push function gives it.
- **The hit of a command waits for the run of the packet phase.** The twelfth text had it, with
  the deviation DMG-DEV-005. A later command of the same tick then reads the target as it was
  before the hit. Determination 11 rules it out.
- **A public apply function of each owner over `&mut World`, which the settle calls.** The
  twelfth text had it for three kinds of request. Each owner then has a second entry to its
  apply, each effect must call the owners in the right order, a knockback of a hit needs a path
  of its own from the damage plugin to the motion plugin, and no report set and no filter of a
  host sees the command. One schedule gives each of these with the systems that exist.
- **The preview of `/damage` also reads the hits that wait.** It repairs the result of `damage`
  only. Each other command still reads the old state.
- **Each effect writes the components directly.** The component then has a writer outside its
  owner, which determination 3 does not allow.
- **The stamp `StepOutcome::stepped_at` as the one step test.** A render crate cannot name
  `StepOutcome`, and an entity of the client with no body has none. A render crate reads only
  `Age`, and `ticked` over `Age` serves each reader that calls it.
- **`ticked` stays in `mcrs_minecraft_engine_entity_visual`.** The eleventh text had it, with an
  edge from the motion crate to the visual tick crate. The function reads only `Age`, so its home
  is `mcrs_minecraft_engine_entity_motion_state`, with no such edge.
- **A macro that generates the owned components.** It hides each type name from a text search,
  and the macro rule of the skill `rust-style` does not allow it.
- **Other names than the suffix `State`.** The suffix has one meaning after the two renames, and
  a component and its value stay two names.
- **A side in the function of the motion row.** The row is a fact of the type. Only the expiry
  test reads the field that differs, and it has the side.
- **The grid row of a dead body in the apply.** The apply then reads a position, which DMG-CRW-002
  does not allow.
- **The pass of the client writes `Age`.** Then `Age` has two writers on the client, and the test
  `ticked` is true for a body that the visual tick did not advance.
- **A fixed shape of `FluidContact` in this RFD.** The eleventh text had it. The shape depends on
  whether a player of the server gets `Body`, which step 6 decides.
- **A sort only at the call point of `WorldWrite`.** A request of a system after that call point
  then applies at the packet phase in the order of the schedule. PHY-CMP-015 does not allow it.
- **A public pending list of each owner, with filter sets, as the hits have.** It gives the same
  plugin point with one more resource type for each owner. A filter over the messages needs none.
- **A list of awake bodies.** The rebuild and the AI visit each body in each tick, so the list
  does not lower the order. Each wake cause must feed it. The two scenes at rest can reopen it.
- **The hit list as a message.** It is possible: a filter can drain the messages and write back
  what it keeps. It gains nothing here. The push parameter must stay, because it gives each hit
  its sequence and the key of its target. The filter sets on the resource exist today.
- **A dirty mask beside the attribute message.** Two signals for one fact, and the mask serves
  one reader.
- **One `Vitals` component.** Each count of a timer is then a change for each reader of the health,
  and three kinds of writers share one component. The maintainer ruled for the split.
- **A stored velocity of a player on the server.** No code inserts it today. A knockback of a player
  needs only a packet.
- **Movement levers of the player as attribute modifiers** (#1295). `update_attributes` removes a
  modifier that only the client adds, and `jump_strength` 0 does not stop a jump with
  `jump_boost`.
- **Packet hits after the pass.** A hit from a packet then applies one tick of motion later than
  ATK-ORD-002 states.

## Risks

- The split adds query columns to the pass. More columns can cost cache misses. The bench of step
  3 shows it.
- `apply_body_requests` is serial. A tick with many requests, for example a large explosion,
  pays for each request on one thread.
- A command is not guarded by type. Two systems that write `Steering` of one mob compile. The
  check `component-owner` covers it when it exists.
- A message that no system drains is dropped after two updates of its world. Each apply point of
  an owner has no run condition that can skip a tick with a request.
- An accepted hit reads the attributes at the apply, and each hit reads its gate. A scene with
  many hits in one tick, such as the pens, pays the gate for each hit. Criterion 5 measures it.
- A filter of a host before one call point does not see the requests of another call point. A
  host that filters each request adds its system before each set.
- `Arrival` is open to each source. Two systems with no schedule order that both send `Arrival`
  requests for one target give an order that the schedule decides. The review holds it.
- The candidate lists of the crowd hits copy keys in each tick of a full pen. Criterion 5 measures
  it.
- The trait `BlockSource` is a new public trait of layer 5. A host of layer 5 must implement it or
  take the source of `mcrs_minecraft_engine_physics`.
- A relative request reads the stored value at its apply. A source that computes a value from a
  body that it read, and sends it as an absolute request, loses each request before it. The type
  cannot stop it, and the review holds it.
- A reader of `Died` that takes the position from the target reads the position of a body that
  fell. The death position is the field of the message.
- The position of a hit entry is read at the push. A new source that pushes a hit before a system
  that moves its target gives a wrong death position. The review holds the edges.
- `ticked` is right only for a reader that runs in each run of the writer of `Age`. A new reader
  with a run condition of its own reads an old step as a new one. The review holds it.
- A reader of `Died` or `Damaged` in two report sets with a `MessageReader` acts two times for one
  fact. The review holds the one cursor.
- A run of `CommandSettle` has a fixed cost for each command with an effect. A function with
  many such commands pays it for each. Commit 6 measures it.
- A reader of a fact of a command that writes state and is not in `CommandSettle` acts in the
  packet phase. A later command of the same tick then does not read that state. The review holds
  the list of such readers.
- An apply system is one more instance in `CommandSettle`. State of an apply that lives longer
  than one run, in a `Local`, is then two states. The review holds that such state is a resource.
- The gate of a frozen game is one condition for the world. It is exact only while no entity rides
  another. The RFD of the mounts must replace it for the timers, the AI and the pass together.
- The view of a frame is `Orientation` turned by the pending turn. A reader of a frame
  that reads only the component shows the rotation of the last step.
- The function of the motion row builds one row in each step. The bench of commit 14 measures it.
- The bucket index costs `O(t × 1025)`. A spread of few bodies over many tiles makes the index
  larger than the rows.

## Open questions

The maintainer answered question 5 again. The spec author answered questions 3, 4 and 15 in the
specifications. Questions 20, 21 and 23 are closed by the review of the eleventh text. For each
other question, this text takes the answer that the author recommends, and the maintainer can
override it. Question 7 waits for its two measurements, questions 18 and 24 wait for the spec
author, and question 25 waits for the maintainer.

1. **The holes of the type guard.** Answer taken: accept `mem::swap`, `take` with an `insert`, the
   `remove` before a spawn function, `Mut::set_changed()`, and `Age` with one owner crate on each
   side. The public `Transform` of a player is
   accepted only until step 6, which ends it.
2. **The owner crates on the client.** Answer taken: the request part is a plugin of its own in each
   owner crate, and the client adds only that plugin.
3. **The position in `StepOutcome`.** Closed. DMG-CRW-002 gives a crowd hit its candidate list, and
   the apply reads no position of a body. `StepOutcome` gets no position after the step.
4. **The removal tick of a dead body.** Closed. DMG-DTH-003 states `D + 19` or `D + 20` by the place
   of the hit, and `D + 19` for each hit that kills a player. Section "The health and the timers"
   has the two
   systems that give these ticks.
5. **The size of the pull request.** Closed. About 290 files in the physics, damage, attribute, AI,
   player and client domains. The maintainer confirmed one pull request for steps 1 to 3, as an
   exception to the split rule of AGENTS.md, and merges it by hand.
6. **The entry limit of `mcrs_minecraft_engine_player_state`.** Closed. `game_mode.rs` stays. The
   redesign of RFD 51 gives two steps, in its order: delete the function `abilities`, which repeats
   a table of the data crate; put `ClientOnGround` into `movement.rs`, its one writer.
   `OwnAttributesSet` stays. The crate has 15 entries after commit 7, which is the limit. Section
   "Components and owners" has the count. No public mutator of `TeleportSync` leaves the crate, and
   no crate is cut.
7. **The full visit of bodies at rest.** Answer taken: no list of awake bodies, and no exception
   now. The author measures the scenes "At rest" and "At rest, with input" first, and then asks with
   the two numbers.
8. **The damage crate reads `Attributes` and the entity type.** Closed. `Mob::kind` and `Mob::uuid`
   go in commit 11b, a `refactor` commit of its own before commit 14. No fallback is necessary. The
   attribute crate uses the mob crate for the filter `Mob`, two required components, `Mob::kind`
   and one edge to `MobPublish`. Commits 9, 11b and 14 delete each use. Each edge of the order is
   in the crate of its consumer, after `AttributeEdits`.
9. **The count in `HurtTimers`.** Answer taken: keep the count. Commit 5 adds a test of the load
   path: a loaded entity with a timer above 0 or with a death time is in the work list.
10. **The game mode in the damage apply.** Answer taken: the builder reads `PlayerGameMode` at the
    hit through one function of `mcrs_minecraft_game_mode`, and no copy is stored.
11. **The owner crate of the state of the local player.** Answer taken: the motion plugin owns the
    body, the rotation and `PlayerGait`. `mcrs_minecraft_client_local_player` is the source
    of the command `LocalInput` and of requests. `LocalMotion` goes.
12. **The check `component-owner`.** Answer taken: a lint of `mcrs_lint`. The driver generates the
    list of exceptions, the maintainer approves each line, and a pull request only removes lines.
13. **The deferred `Invulnerable`.** Answer taken: defer it. The field of the player file
    stays a value of the file, and a load and a save keep it.
14. **The filter of a request.** Answer taken: a filter system over `Messages<T>` before a public
    set. The hits keep their filter sets on the resource. The reason: the push function gives each
    hit its sequence, and the sets exist today.
15. **A player in a frozen tick.** Closed. CMD-TICK-012 and DMG-PLR-002 state it: a player does
    both parts of its tick in a frozen tick, and an entity that does not tick keeps its counters.
    Section "The health and the timers" has the systems, and the gate for a passenger of a later
    mount.
16. **The step of the local player.** Closed. The motion plugin owns the step. It is a private
    system, generic over the block source of the side. No public function and no public system
    parameter holds mutable access to an owned component, and no body is copied.
17. **A command of a client against the packets of its tick.** Closed. PHY-ORD-018 states that the
    commands of the clients of one interval run before its other packets, in the order of
    arrival. The code runs the commands in `FixedPreUpdate`, after the dispatch of the inbound
    packets, and applies the hits of the packets after the commands.
18. **The fluid contact of a player that does not move.** Open, for the spec author. A block can
    change at such a player. The specification must state whether the contact changes in that
    tick. The answer decides how many write paths the contact of a player needs. No code of this
    RFD depends on it: the contact comes with the fluid feature, after step 6.
19. **The equipment modifiers after a reset of the attributes.** Open, for the feature. Either the
    equipment source reads the edit of the kind "clear each modifier" or "reset to the bases", or
    the sender of that edit sends the slot changes again. A test of a respawn in armor decides.
20. **The names of the values inside the owned components.** Closed. Each owned component is its
    own type, and the value inside it has the suffix `State`. The suffix has one meaning: commit
    7 renames the component `TeleportState`, and step 3b renames the kernel input `PlayerState`.
    No macro generates the types.
21. **The motion crate depends on `mcrs_minecraft_entity_visual`.** Closed. The edge is accepted
    for `ClientEntity`, until the follow-up issue "client entity ids" gives a client entity
    `EntityUuid` and `EntityType` and deletes `ClientEntity::uuid` and `ClientEntity::kind`. That
    issue is to be opened. `ticked` moves beside `Age` in commit 11, so the motion crate takes no
    edge to `mcrs_minecraft_engine_entity_visual`.
22. **The owner of the arm swing of the client.** Open. No issue owns one swing component for the
    two views of the client. The author opens the issue before that feature is built.
23. **A reader of a death position outside the report sets.** Closed. `Died` holds the position,
    so a reader in each set gets it. The rule is: no `Died` is written outside a run of the apply
    function that has its own report set.
24. **A second hit of a command in the same tick.** Closed by determination 11. The run of
    `CommandSettle` after each command applies its hit, so the preview of a later `/damage` reads
    the health and the cooldown after the earlier hit, as in the game. DMG-DEV-005 goes.
25. **The run condition of `publish_motion`.** Closed. `publish_motion` reads no `ticked` and
    keeps its run condition `has_motion_work`. The one fact that it needs from a step with no
    move is the bounce. The pass puts each body whose step bounces in `Movers`, and
    `publish_motion` reads the bounce from `StepOutcome::kernel` of each mover. An idle tick runs
    no system for it.

26. **The other effects of a command that wait.** Open, for the maintainer. Determination 11
    covers each effect. This RFD repairs the effects on the components of its owners. Section
    "The effects of a command" lists the effects that still wait: the spawn of `summon`, the
    block write of `fill`, a `tp` or a `gamemode` across worlds, and a command whose source is
    in another world. The author recommends one issue for each, directly after step 3. The spawn
    comes first, because a function that summons an entity and then selects it is frequent.
27. **The readers of a death by a command.** Open, for the spec author. No specification states
    whether the drops of a death exist before the next command of the same tick. The answer
    decides which readers of `Died` join the report set of `CommandSettle`. Until then,
    `drop_inventory` joins it, because it writes the inventory of a player.
28. **The executor of `CommandSettle`.** Open, for the implementer. The run has few systems and
    runs on the thread of the command executor. Commit 6 measures the run, and its pull request
    states the number and the executor.
29. **A body of the server with no key.** Closed. The query of the pass asks for `EntityUuid`, so
    such a body never steps, and nothing reports it. `Body` cannot require the key: the default key
    is 0, which gives a wrong phase, a wrong random stream and a wrong crowd order with no error.
    Answer taken: the spawn function of the server, `spawn_server_body`, takes the key and the
    entity type. It inserts `EntityUuid` and `EntityType`, and then calls `spawn_body`. Each
    spawner of a body on the server calls it: `spawn_mob_entities`, `begin_falls`, `spawn_motions`
    and `TestScene`. `spawn_body` takes no key, because the client calls it with
    `ClientEntity::uuid` as the key.

## Resolved questions

1. **Place of the rebuild.** At the start of `Simulate`. Only there it meets PHY-CMP-021, and only
   there a spawn or a teleport of the tick is in the grid of the tick.
2. **Exact-parity mode.** Dropped. No code exists, and it would be a second model of the order.
3. **Rows and entities.** A row names its entity through `MobIndex`; `BodyGrid` has no type
   parameter.
4. **Other parts of the old document.** No RFD is needed for sections 7.4, 7.5 and 8. Step 9 files
   them as issues.
5. **One position.** It is its own change, step 6, directly after step 3b.
6. **`Rest`.** Delete it, unless the spread bench, the scene "At rest" or the scene "At rest, with
   input" shows a gain above the noise.
7. **Two apply points.** Accepted: one apply function at two places in the schedule, as ATK-ORD-002
   requires. The damage plugin has five systems that write: the apply of the hits,
   `apply_health_requests`, `count_timers`, `count_player_timers` and
   `clamp_health`. The first two have two places each, so the schedule of the server has seven
   places. The apply of the hits is also in `CommandSettle`, which the command executor runs
   after a command with an effect (determination 11). That is no place of the tick schedule.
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

The pass of a second agent ran on the first text. That text applies its verified findings, and
the maintainer answered its open questions. A review pass of the skill `the-fool` read the first
amendment of step 3. The maintainer ruled on its findings: one flag `NoGravity`, a dead body that
falls, exactly one writer for each component, `MoveRules` for #1295 and one pull request. A
second pass read that text. The maintainer ruled again: one writer also for `Vitals` and the
`Transform` of a player, no exception for a dead body, and no latency of a request. A third pass
showed that one writing system, a stored `Body` that is always current and no latency do not go
together. The maintainer ruled for one owner plugin with a fixed set of systems, and amended
determinations 3 and 5. A fourth pass read that text. The maintainer ruled for a split of
`Vitals` by kind of data, and for commands before the attacks of a tick. This text applies those
rulings. A read of the code for bundles, copies and second writers then covered the same domains.
The sixth text adds section "The other components of the same domains", step 3b, and commits 14
to 16, and it makes each list of requests a message. A red-team pass read the sixth text against
the code at commit `a8989180b1`. The seventh text applies its findings. They are the component
`EntityType`, the `Sprint` projection, one writer of `Age` on each side, and the order tag and
the filter of a request. They are also the two stages of the defence, the deferred
`Invulnerable`, the full lists of the attribute writers and readers, the second scene at
rest and the lint. A second red-team pass read the seventh text against the same commit, and the
spec author changed DMG-DTH-003, DMG-CRW-002 and POSE-CLI-001. The maintainer ruled: no fact has a
duplicate, and no component holds several kinds of data. The eighth text applies the three.
`LocalMotion`, `Sprint`, `MotionKind`, `Mob::kind`, `Mob::uuid` and the copies in `MobControl` go,
and `StepOutcome` gets no position after the step. The count of the timers has one system for a
player and
one for each other entity. Each request type has the same order tag and the same sort. The
maintainer confirmed one pull request for steps 1 to 3. A third red-team pass read the eighth
text against the same commit, and the spec author stated the tick of a player in two parts and
its counters in a frozen game (DMG-PLR-002, CMD-TICK-012). The ninth text applies both. The
attribute crate names no consumer, so the owner crates make no cycle. A body gets `EntityUuid` at
its spawn. The motion plugin owns the step of the local player, its gait and its rotation, and the
pose and the rotation of the local player have one place each. The prediction log holds the three
speeds. The motion row has no side. The player counts its damage cooldown apart from its hurt
time and its death time, also in a frozen tick. Open questions 6, 8, 15 and 16 are closed. A
fourth red-team pass read the ninth text against the same commit, and the spec author closed the
questions of the dying state and of the cooldown of a player (PHY-DEV-016, DMG-PLR-002,
ATK-DEV-007). The tenth text applies the findings. A body request is absolute or relative, and the
apply removes none. `OwnAttributesSet` stays in its crate. `spawn_body` takes no key. Each step is
a private system over a block source. The look has one message, and the input plugin is the one
writer of `LocalInput`. `Died` holds no position. Section "Extension points for planned features"
names the public point of each planned feature. No review pass read the tenth text. A read of the
structure of a branch with planned features gave a list of the points that such features need. The
maintainer ruled: no generic wrapper, for the motion and for the health. The spec author moved the
commands of the clients before the other packets (PHY-ORD-018), stated the death position
(DMG-DTH-002) and allowed each order across targets for a write on its target alone (PHY-CMP-015).
The eleventh text applies these. Each owned component is its own type with private fields. The
fluid contact is one open component with one writer for each kind of entity, `Air` is a component
of the damage plugin, and a player of the server has one place for its fall distance. The two new
edges of the motion crate keep the layers, and the cost of one is an open question.
Each run of the apply of the hits has
its report set directly after it, for the death position. Question 17 is closed. A fifth red-team
pass read the eleventh text against the same commit, and its review closed questions 20, 21 and
23. The twelfth text applies the findings. `Died` keeps its position, and the hit entry holds
its source. The settle of a command applies no hit. A reader in several report sets has one
cursor. One function `ticked`, beside `Age`, is the step test of both sides, and the stamp of
`StepOutcome` goes. The suffix `State` has one meaning, and no macro generates the owned
components. `Age` has a private field. The shape of the fluid contact waits for step 6. The spec
author then recorded the hit of a command that waits as the deviation DMG-DEV-005. The maintainer
ruled it out: data packs and functions are scripts in the game, and a command reads what the
command before it wrote. The thirteenth text applies the ruling as determination 11. The command
executor runs the schedule `CommandSettle` after each command with an effect, each owner applies
its requests there with the system that it has, and the deviation goes. Question 24 is closed. No
review pass read the thirteenth text yet.

## References

- RFD 1: Requests for Discussion.
- RFD 2: Mission, principles and values.
- RFD 27: Cut the physics kernel into eight crates.
- RFD 57: Entity replication inside the dimension world.
- `docs/spec/entity-physics.md`, `docs/spec/entity-damage.md`, `docs/spec/entity-ai-timing.md`,
  `docs/spec/player-attack.md`.
