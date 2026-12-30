# RFD 58: The entity physics pass

- Authors: andreypfau
- State: discussion
- Labels: engine, physics, simulation

This RFD gives the design of the entity physics pass of a dimension world. The pass moves every
server-simulated entity in one tick: collision, gravity and the push between entities. Read this
RFD before you change the pass, the push or a component of a body. Also read it before you add
a write from one entity to another.

The maintainer made the determinations in section "Decision". The rest is a proposal of the
author, and the maintainer can override each detail. The code is the source of truth for the fields
of each type. This RFD names the crate and the type.

## Terms

- **Pass**: the one parallel system that steps each server-simulated entity once in a tick.
- **Body**: an entity that the pass steps or the push reads as a neighbour. Mobs, items, falling
  blocks and players are bodies.
- **Section links**: the list of the entities that each section holds. It is the one spatial index
  of entities (section "The search of near entities").
- **Push step**: the system that computes the push of each mob before the pass.
- **Owner**: the one plugin that writes a component, with a fixed set of systems in a fixed order.
- **Owned component**: a component with an owner. Its field is private to the crate of the owner.
- **Command**: a component that one source writes and the owner of other state reads, for example
  the input of a mob.
- **Request**: a message to the owner of a component. The owner applies it at a call point.
- **Call point**: a public system set where the owner applies one kind of request.
- **Outbox**: the per-thread lists that the pass appends to.
- **Apply step**: the serial systems that apply the hits and the requests after the pass.

## Problem

The design before this RFD had these faults.

1. **One component had many writers.** `MotionState` held the whole entity row. The pass, the
   write apply, the attribute projection and the client receive wrote it. Change detection could
   not tell a write of the pass from another write.
2. **The grid had an incremental owner.** It kept slots, tile edits and three removal readers, and
   it still visited every slot in each tick. The upkeep was not proportional to change.
3. **Copies existed only to feed the kernel.** A system copied attribute values into the living
   part, and a message carried the choice of the AI into the pass.
4. **Two step paths.** A body with no living part took a second path. Each path repeated the wake,
   the age, the expiry and the test "moved".
5. **Three write queues** carried writes to entities, with two order modes.
6. **Players were not bodies on the server.** Mobs and players did not push each other.
7. **`docs/physics-architecture.md` describes much that is not built**: collider and explosion
   groups, dependency counters, an exact-parity mode and a player row table.

## What is known

Each statement is a read of the code unless it says otherwise.

- The kernel reads the block storage in place, through `BlockWorld` over `WorldView`.
- A block write of a system is a turn of `apply_blocks`. A placement or a break of a player
  is in the world before the next packet of the dimension ([RFD 65](0065-block-rules-and-placement-writes.md)).
  `run_block_simulation` runs the block ticks in `TickSet::WorldWrite`. So the pass and the AI
  read the blocks of the end of the previous tick with the writes of the players of this tick. A
  fall starts just after the block tick, so the pass of the next tick reads the cell that it left.
- The AI applies a decision in the tick in which it makes it. It runs in `TickSet::Decide`,
  after `TickSet::ClientInput` and before `TickSet::Simulate` (AIT-LAG-013).
- No crate has a passenger or a vehicle relation.
- No code stores a velocity of a player on the server. The own client of a player owns that
  velocity.
- The hits have a plugin point: the sets `DamageSet::PacketFilter`, `DamageSet::Filter` and
  `DamageSet::PlayerFilter`, where a system can change or remove a hit.
- Measurement: the tick of 50,000 walkers and 50,000 items takes 3.64 ms (3.58 to 3.70) on 16
  threads of an Apple M4 Max. Half of the walkers have a `Steering`. Command:
  `CARGO_BUILD_RUSTC_WORKSPACE_WRAPPER= cargo bench -p mcrs_minecraft_engine_physics --bench
  entity_pass -- --warm-up-time 2 --measurement-time 10`.

## Decision

The maintainer made these determinations.

1. Physics runs as one parallel pass. It serves 100,000 mobs in one dimension world.
2. The body grid is rebuilt for each pass. Nothing keeps it up to date incrementally.
   (Superseded: the grid is removed. See "The push neighbours".)
3. Each component has one owner: one plugin, with a fixed set of systems that write it in a fixed
   order. No code outside the owner writes it.
4. One step path serves every kind of body.
5. A write to another entity is a request to the owner of the component. The owner applies the
   requests serially, in the order of the game, at fixed points of the tick.
6. Players are in the body grid like other bodies. (Superseded: the grid is removed. The sections
   hold players like other bodies.)
7. A bench at 100,000 mobs proves the budget.
8. Logic without Bevy is a function over borrowed data. A Bevy query item passes straight in. No
   table, roster or snapshot copies ECS data so that a kernel can avoid a query.
9. An optimization does not make the code or the mental model more complex.
10. A dimension is one world, with no cells, halos or shards. What crosses worlds goes through
    `DimInput` and `DimOutput`.
11. A command reads the world after the effects of each earlier command of the same tick, as in
    the game. A data pack function is a script. An effect of a command that applies in a later
    phase is a defect, not a deviation.

The reasons:

- A rebuild costs the same order as the upkeep, because the upkeep also visits each body. It has
  no state that can go wrong between ticks. (Superseded: the section links exist for other searches,
  so a grid is a second index of the same positions.)
- One owner makes `Changed<T>` a real change of `T`. A reader takes a plain query and sees the
  current value after each step of the owner.
- A request keeps the order of the game in one serial place. The pass stays free of writes to
  other entities, so it does not depend on the count of threads.

### Writes of the motion components

This section supersedes each text below about `Body`, `Orientation`, `PlayerGait`,
`apply_body_requests`, `BodyRequest`, the local request and the owner of the motion components.
Determinations 3 and 5 do not apply to the motion components. `Body`, `Orientation`, `PlayerGait`
and `BodyRequest` no longer exist.

The motion components are the truth. Any system writes them with a plain write. There is no
request message. This table gives the present writers.

| Component | Crate | Writers on the server | Writers on the client |
|---|---|---|---|
| `Transform` | `mcrs_minecraft_motion_state` | the pass; `EntityTeleportRequest`; for a player, also the accepted moves, `apply_player_requests`, the restore at the join and each system that moves the player | the receive systems, the passengers, the orb move, the local step |
| `Velocity` | same | the pass; the knockback of a mob; `EntityTeleportRequest`, for a mob. A server player does not have it | the receive systems, `tick_velocities`, `stop_passengers`, the local step |
| `OnGround` | `mcrs_minecraft_motion_state` | the pass; the accepted moves of a player; `EntityTeleportRequest`; `apply_player_requests`, for the arrival of a teleport | the receive systems; the pass, for a simulated entity |
| `FallDistance` | `mcrs_minecraft_motion_state` | the pass; the accepted moves, the respawn and the restore of a player | the pass |
| `Contacts` | `mcrs_minecraft_engine_entity_motion` | the pass | the pass |
| `BodyRotation` | `mcrs_minecraft_motion_state` | the pass, with the body turn; `EntityTeleportRequest` | the pass |
| `NoGravity` | `mcrs_minecraft_engine_entity_motion` | the spawn | the spawn, the receive systems |

- The spawn of a body gives each component its start value.
- A server player has `OnGround` as a required component of `Player`. The saved state of a player
  holds no second copy of the fall distance.
- A server player has `FallDistance` when a plugin reads it. A save that holds a fall distance also
  gives the component to the player. **Superseded**: `FallDistance` was a required component of each
  server player. Section 9 of [RFD 84](0084-memory-of-idle-players.md) gives the reason.
- A server player has no `Velocity`: its client does not send one. The state of the player file keeps
  the saved value, so no query can read it as the present velocity.
- On the client, the visual `Motion` requires `OnGround`. Thus each entity that a client draws has
  it. `OnGround` is in `mcrs_minecraft_motion_state`, because the render path reads it.
- The writes of one tick apply in the order of their systems or observers. A later write reads the
  result of an earlier write.
- A system that writes them runs before the pass, when the pass must use the value in the same tick.
- The pass wakes a body by change detection. The writes of the pass itself do not wake it.
- The motion replication appends a written body to `Movers`, because only it reads the list. One
  system does this for a `Still` body. A second system does this in a frozen game.
- A writer of `Velocity` does not write the velocity of a `Still` body.

### One teleport request

A teleport of a player and of a mob is one command, `EntityTeleportRequest` of
`mcrs_minecraft_engine_player_state`. This supersedes `PlayerTeleportChange` and the teleport
request that refused a player.

- The request triggers `EntityTeleportChange` before the move. An observer cancels the move or
  changes its destination.
- What the observers queued applies before the move. The request then reads the entity again. An
  entity that is gone gives a refusal and no `EntityTeleported`.
- An observer can queue a second teleport of the same entity. That teleport completes first and has
  its own event. The place in the event of the first request is then the place of the second
  teleport, not the place before the request.
- Each completed move triggers `EntityTeleported` one time. It carries the place that the entity
  left, and the `spot` of the arrival. With `ArrivalSpot::WorldSpawn` the place is not final: the
  search for the ground of the world spawn can follow. A move that is refused, cancelled or lost has no such event.
- For a mob and for a player that stays, `EntityTeleported` occurs inside the request. The
  components have their new values, and the position packet is in the queue. When a level entry or a
  level load waits for the player, the event occurs at the placement that completes it.
- For a player that changes dimension, `EntityTeleported` occurs only in the new dimension. It
  occurs after the placement and the position packet. The old place crosses in the arrival.
- A join, a respawn, a repeat of a position packet and a movement correction trigger neither event.
- A mob does not change dimension (CMD-TP-023).
- The request sets the on-ground flag of a player (CMD-TP-024). For a player that changes
  dimension, the new dimension sets it.
- One function places a player, for the request and for `apply_player_requests`.
- The last order for the place of a player wins. The request itself replaces what waits, before it
  triggers `EntityTeleported`. Thus a placement that an observer of the event writes stays.
- A teleport discards a plain placement that waits for the player. It takes over a level entry, or a
  placement that starts a level load. The teleport gives the place. The replaced order gives
  the kept data and the place that the player left. The player then moves one time, at that entry,
  with one position packet and one `EntityTeleported`.
- `engine_player_state` owns the queues of the placements, the level entries and the departures.
- `DepartureRequests` alone holds the destination of a player that leaves. A respawn in another
  dimension is an order there. A later teleport takes it over: the client gets one respawn packet
  with the kept data of the respawn, and the player appears at the place of the teleport. When that
  place is in the present dimension, the departure becomes a level entry of that dimension.
- The fields of `Arrival` are private. Its constructors take the resolved transform and the
  relative step, so that the packet and the server agree.
- A later portal uses this request. This supersedes `ChangeDimensionRequest` and its cause.
  It also supersedes `RespawnDepartureRequest`.

## Design

### The shape of an owned component

- Each owned component is its own type in the crate of the owner. Its field is private. Its read
  functions are public, and its mutators are `pub(crate)`.
- The component holds one value of a rules crate. That value has the suffix `State`, for example
  `BodyState` or `HealthState`. In these crates the suffix has no other meaning.
- The type has no `Clone`, `Default`, `Reflect` or `Deserialize`. Its constructors are private
  to the owner crate.
- The owner declares the existence of its components. It uses required components, component
  hooks, observers and `register_required_components`. A spawner inserts no owned component of
  another crate by hand. `spawn_health` and `spawn_attributes` still replace the components
  (open question 10).
- `Health` requires `HurtTimers` and `HitRecord`. An insert hook of `Health` inserts or removes
  `Dying` to agree with the health. An observer of the damage plugin gives the start health to an
  entity when its `Attributes` arrive, with `insert_if_new`.
- The owner defines the persisted form of its components, with a private constructor. The save
  plugin registers that form. `mcrs_minecraft_engine_mob_attributes` defines the saved form and the
  carried form of `Attributes`. The restore of a save is a write kind of the owner (section "The
  write queue"). The health of a player has no form of its owner yet (open question 11).
- The plugin of an owner initializes each resource that its systems read. A plugin adds each plugin
  whose components its systems read, when that plugin is not in the app. `EntityPhysicsPlugin`,
  `HealthPlugin` and `PlayerDeathPlugin` add `MobAttributesPlugin`. `DamagePlugin` adds
  `HealthPlugin`. `HealthRequestPlugin` adds `HurtTimerCountPlugin`.
- A host adds only the plugin that it needs, and not the plugins that this plugin adds. Bevy panics
  when a host adds `MobAttributesPlugin` after a plugin that added it.
- A system whose population always has `Attributes` reads it as a required term of its query. It
  uses no default for an entity without `Attributes`. Open question 13 lists the readers that are
  not checked.
- Superseded: a spawn does not compare a start with the motion row. An observer of the kind of the
  entity adds the motion components that the type needs and that the caller did not give. See
  [RFD 67](0067-plugin-owned-entities.md), "A spawn is a bundle". The old text of this item and of
  the next one follows.
- The start of a body has two types. `LivingStart` holds the orientation and the gait, and
  `LifelessStart` does not. `spawn_motion` and `spawn_server_entity` compare the start with the motion
  row of the entity type. On a mismatch they insert nothing and return a `BodyStartError`.
- A spawner calls `StartKind::check` before it changes the world. On a mismatch it changes
  nothing. The `BodyStartError` of `spawn_server_entity` is the last guard.
- No bundle with an owned component leaves the owner crate. No macro and no generic wrapper makes
  these types.
- No public function and no public system parameter of an owner crate holds mutable access to an
  owned component. So no crate outside the owner runs a step.

An owner never marks a change that it did not make. It uses one of two forms:

- **Compare, then write.** The owner computes the new value on a copy and writes it with
  `set_if_neq`. The damage plugin and the attribute plugin use this form.
- **Lend to the kernel.** The pass lends `Body`, `Gait`, `Orientation` and `Rest` to the kernel
  for a body that it steps. No reader takes these components with `Changed`.

The type guard has holes that the review holds: `mem::swap` of two components, `take` with an
`insert`, a `remove` before a spawn function, and `Mut::set_changed()`. The check
`component-owner` covers the rest (section "The owner check").

### Ownership

Kind is one of the four kinds of the skill `bevy-ecs`: truth, derived, materialized derived, or
temporal fact. A command is truth with one source.

| Component or resource | Crate | Owner: the systems that write it | Kind |
|---|---|---|---|
| `Body`, `Orientation` | | superseded, see "Writes of the motion components" | |
| `NoAi` | `mcrs_minecraft_engine_entity_data` | the spawn, the plugins | truth |
| `Gait` | `mcrs_minecraft_engine_entity_motion` | the pass, with the body turn. Only a living body has it | truth |
| `PlayerGait` | | superseded, the type no longer exists | |
| `Rest` | `mcrs_minecraft_engine_entity_motion` | the pass | materialized derived |
| `Age` | `mcrs_minecraft_motion_state` | the pass on the server; `tick_entities` of the visual tick on the client | truth |
| `StepOutcome` | `mcrs_minecraft_engine_entity_motion_state` | `spawn_motion`; the pass | temporal fact of one step |
| `Movers` (resource) | same | cleared at the start of a tick; each writer of a body appends, so an entity can occur twice; the reader sorts and removes the duplicates once | materialized work queue |
| `BodyGrid` | | superseded, the type no longer exists | |
| `InSection`, `SectionEntities` | `mcrs_minecraft_engine_section` | the section membership plugin of `mcrs_minecraft_engine_world` | materialized derived |
| `LargestEntity` (resource) | same | the section membership plugin | materialized derived, it only grows |
| `Shoved` | `mcrs_minecraft_engine_entity_motion`, private | the push step writes it; the pass takes it | temporal fact of one step |
| `Health`, `HurtTimers`, `Dying` | `mcrs_minecraft_engine_health` | the apply of the hits; `apply_health_requests`; `count_timers`; `cool_players`; `count_player_timers`; `clamp_health` | truth |
| `HitRecord` | same | the apply of the hits | truth |
| `Air` | `mcrs_minecraft_damage`; the damage plugin gives it to each `Player` | the air step, with its feature; `apply_health_requests` | truth |
| the timer work list | same | the apply of the hits, `apply_health_requests` and the insert hook of `HurtTimers` add; the count systems remove | materialized |
| the immunity table by entity type | same | one system, when the registries change | materialized derived |
| `Attributes` (holds `AttributeInstances`) | `mcrs_minecraft_engine_mob_attributes` | `apply_attribute_edit` | truth |
| `TeleportSync`, `PlayerSprinting` | `mcrs_minecraft_engine_player_state` | the packet observers; `apply_player_requests`; for `TeleportSync`, `EntityTeleportRequest` | truth |
| `EntityUuid`, `EntityType` | the key crates | only the spawner | truth, fixed at the spawn |
| `Steering` | `mcrs_minecraft_motion_state` | `decay_steering`, then `navigate_mobs` or `search_paths` for a mob with a `Navigation`, or a system in `MobSet::Order` or `MobSet::Override` for a mob without one | command |
| `Navigation` | `mcrs_minecraft_mob_control` | the orders: the mind in `think_mobs<A>`, then each system in `MobSet::Order` and `MobSet::Override`; the result: `navigate_mobs` and `search_paths` | truth; the order is a command |
| `PathWalk` | `mcrs_minecraft_mob_control` | `navigate_mobs` and `search_paths` | truth |
| `MobControl` | `mcrs_minecraft_mob_control` | the mind in `think_mobs<A>`; `navigate_mobs` and `search_paths` | truth |
| `MalusTable` | `mcrs_minecraft_pathfind` | the plugin of the mob type, or the plugin that drives the mob | truth |
| `LocalInput` | `mcrs_minecraft_player_motion_state` | the tick system of the input plugin of the client, or of a bot | command |
| `MoveRules` | same | one system of the host | command |
| `OrbTarget` | `mcrs_minecraft_engine_entity_motion` | the receive systems of the client | command |
| `MotionHold` | `mcrs_minecraft_engine_entity_motion_state` | a plugin that holds a body; no system of the server inserts it | command |
| `MobAiState<A>` | `mcrs_minecraft_engine_mob_ai` | `set_mind` and `clear_mind` on the commands of the mob, else the default mind from the `KindMindPlugin` of the mob type; `think_mobs<A>` | truth of the mind |
| `AiMemory` | same, private | `think_mobs<A>` | truth of the mind |
| `Motion.previous` of the local player | `mcrs_minecraft_client_player` | the capture system, after the apply systems | materialized; it replaces `PreviousPosition` |

The spawn functions of the motion crate take the entity type. The caller gives a start of the kind
of the motion row of the type. On a mismatch, the functions insert nothing. A reader of a
rotation takes `Option<&Orientation>`, and `None` tells a body that is not living.

These values are derived at each read, and no component holds them:

- `MotionAttributes` and `MotionEffects`, which the kernel takes. The pass builds them for each
  step from `Attributes` and the active effects.
- The motion row of a body: `motion_row` of `mcrs_minecraft_engine_entity_motion`, from the entity
  type.
- `HitGate` and `Defence`, which the builder `Defences` makes at each hit.
- The max health: one function `max_health` over the attribute instances.
- The step test `ticked` over `Ref<Age>`.

These are temporal facts, which are messages: `Damaged`, `Died`, `AttributeChanged`,
`EntityDamaged` on the client, and `StepFact` with its feature. An observer of `Add<Mob>` sees a new
mob, so no message reports it.

These are requests: the hit lists `PendingHits` and `CommandHits`, the player request and the
health request. `BodyRequest` and the local request are superseded. `AttributeEdit` is an event: its
observer applies it at the trigger, so a later packet of the same tick reads the new value.

### Tick phases

The phases are those of `TickSet`. A sync point is a point where the world applies the commands that
systems queued. Each phase ends with a sync point. The section "What a phase queues" lists the sync
points inside the phases.

1. **Commands**, in `FixedPreUpdate`, after `DimInboxDrain::After` and the dispatch of the inbound
   packets. After each command with an effect, the executor runs `CommandSettle`.
2. **`DomainInput`**: spawns and the block-place wake.
3. **`ClientInput`**: the accepted moves of the players, then the health requests. Then the hits
   of the attack packets apply in packet order (ATK-ORD-002), and then the body and player
   requests. These call points have no gate, so they also act in a frozen or paused game. The body
   requests are superseded.
4. **`Decide`, count**: `count_timers` for each entity that is not a player, in `HealthSet::Count`, with the
   freeze gate (DMG-ORD-001 step 1).
5. **`Decide`, AI**: first, the input of each mob that ticks decays. Then four sets run. `MobSet::Think`
   evaluates the minds, which give their orders to the `Navigation` of their mob. `MobSet::Order`
   holds the other systems that order or stop a mob, and `MobSet::Override` those that must have the
   last word.
   `MobSet::Walk` follows or searches the path of each mob with a `Navigation` and writes its
   `Steering`. The effect tick of a later domain runs before the
   AI (PHY-ATT-004).
6. **`Simulate`, push**: `push_entities` reads the neighbours of each mob through the section links
   and writes `Shoved` of that mob.
7. **`Simulate`, pass**: `par_iter_mut` over the bodies. Each body reads the blocks, writes only
   its own components, and appends to the outbox.
8. **`Simulate`, drain**: one system moves the outbox to the hit list. It despawns the removed
   bodies in one batch, sorted by key, so the entity ids do not depend on the count of threads.
9. **`WorldWrite`**: the block phases first. Then `DamageSet::Collect` to `DamageSet::Apply`
   for the hits of the pass. Then `HealthSet::PlayerTick`, the tick of each player with no freeze
   gate (DMG-PLR-002):
   `HealthSet::PlayerCooldown`, `DamageSet::PlayerCollect` to `DamageSet::PlayerApply`, and
   `HealthSet::PlayerCount`. Then the effect tick of each player (EFX-TCK-001). Then
   `DamageSet::Report`. Then the drops of the dead players, the respawns and the entry into a level
   run, and the health and player requests apply, before `Project`. The body requests are superseded.
10. **Merge point**: the grants of the AI proposals (AIT-CPL-002) and the claim arbitration
    (PHY-CMP-017). They are not requests, and this RFD does not design them.
11. **`Project` and `Output`**: replication, as RFD 57 states.

The section links move at two points: `SectionMembershipSet::AfterPlayerMoves`, at the end of
`ClientInput`, and `SectionMembershipSet::AfterPass`, after the pass. An insert of
`Transform` moves a link at once. So the push step reads a player after the moves that the server
accepted in this tick (PHY-CMP-021), and it finds a spawn or a teleport of this tick. The push step
and the pass are a chain in `MotionSteps`, so one freeze gate covers both. The push step only reads
positions. Thus each mob sees the positions of the start of the step, and no copy of a position is
necessary. `ItemEntitySet` runs after `AfterPass`.

### What a phase queues

A command that a system queues in one phase is visible in the next phase. A sync point inside a phase
exists only when the body of a later system of the same phase reads what an earlier system queued.
All systems of the world stop at a sync point, so each one must have a reader:

| Place | What is queued before it | What reads it after it |
|-|-|-|
| `Decide`, after `MobSet::Think` | the changes that a mind makes to its mob | the systems of `MobSet::Alert` |
| `Decide`, after `MobSet::Alert` and before `MobSet::Walk` | the orders and the anger of the mobs | the check of the orders, then the walk |
| `Simulate`, before the item and orb steps | the motion parts of new entities | the systems that step these entities |
| `Simulate`, before the push | the entity ids and the parts of a new body | the push and the pass |
| `Simulate`, after `SectionMembershipSet::AfterPass` | the results of the pass | the items, the effects and the falling blocks |
| `Simulate`, at `FallingBlockSet::LandingReview` | `Landed` | the review and the landings |
| `WorldWrite`, before the apply of the hits | `PendingFall` and the respawn requests | the review of the falls, the air of the players and the hits |
| `WorldWrite`, after the apply of the hits | `Dying` and the falling blocks | the counts of the players |
| `WorldWrite`, after `DamageSet::Report` | the changes that a reader of a death makes, and the items of the closed menu | the drops and the death messages |
| `WorldWrite`, after the respawns | the start state of a new life | `apply_health_requests` and `enter_levels` |
| `Project`, two times | the columns, the sections and the facts about the players | the section stages and tickets, then the wake of the blocks and the death screen |
| after `Project` | the new sections and the slot writes of plugins | the fetch of the section data, the launch of the drops |
| before `Output` | the item entities of the drops | no engine system: Bevy puts a sync point before each exclusive system, here the save of the players |

The systems between `Project` and `Output` are the fetch of the section data, `InventorySet::Drops`
and `InventoryServerSet::Sync`. They read what `Project` queued and finish before `Output`, so a
system of `Output` finds each packet of the tick.

The order of two systems inside a phase thus uses `after_ignore_deferred`, `before_ignore_deferred`
or `chain_ignore_deferred`. A plain edge states that the later body reads what the earlier system
queued. The skipped sync point moves on: the next plain edge of the later system applies the commands
of both. An edge on a set gives this duty to each system of the set.

### The write queue

The text about `BodyRequest` in this section is superseded. See "Writes of the motion components".

A request to an entity goes to the owner of the component. Each kind of request has one list.

| List | Holds | Owner that applies it |
|---|---|---|
| `PendingHits` | the hits of the packets and of the pass | the damage plugin |
| `CommandHits` | the hits of one command | the damage plugin, in `CommandSettle` |
| `BodyRequest` | superseded | none |
| player request | a placement, a sprint stop | the player motion plugin |
| `LifeReset` | the end of the old life of a player, at a respawn | each owner of a value that lasts one life, in an observer |
| `Revived` | the start of the next life of a player, after all resets applied | plugins, in an observer |
| health request | a set by a plugin or a client packet, or a reset on the client (login, respawn) | the health plugin |
| restore | the values of a save, through the persisted codec of the owner | the owner, at the load |
| `EffectEdit` | add or remove an effect, clear the effects | the effect plugin, when the command applies, after `EffectEditReview` |
| `AttributeEdit` | put or remove a modifier, set a base, replace an instance, clear the modifiers, reset to the bases | the attribute plugin, at the trigger |
| local request | superseded | none |

**The two events of a respawn.** The observers of one event have no order, so a reset and a plugin
cannot share one event. `respawn_players` triggers `LifeReset` and then `Revived`. The commands of the
first event apply before the second event starts. An owner resets its value in place, and drops its
queued requests of the old life, in `LifeReset`. Health follows the same rule: the health plugin does not
queue the reset. Thus a value of these owners that a plugin writes in `Revived` stays. The position is
different: the place of a respawn is `RespawnRequest.transform`. `enter_levels` applies it after
`Revived`, so a placement that an observer of `Revived` requests does not stay.

**Hits.**

- A source never builds a hit entry and never calls the kernel `hurt`. The hit list has one push
  function, which takes the target, its key, its position and the value, and gives the sequence.
- A hit holds no tick. The apply stamps the tick of the hit record at its call point, from
  `GameTime` and the tick state. The push function has no time parameter.
- The caller gives the position of the target. The apply copies it into `Died::position`
  (DMG-DTH-002). No system moves a target between the push and the apply.
- The packet phase applies the hits in the order of the packets, with no sort.
- `WorldWrite` sorts its hits by target key, writer key and sequence, and then applies them
  (PHY-CMP-015).
- A crowd hit carries its candidate list from the push step. The apply subtracts each candidate
  that died earlier in the same apply and has a lower key (DMG-CRW-002). It reads no position and
  no section.
- The knockback of a hit is a field of the hit entry. The apply computes it from the result of the
  hit. A knockback on a body is a write of its `Velocity`.
  This supersedes the body request. For a player, the hit report carries it and
  the attack crate sends the packet.

**Requests.**

- A request type is a Bevy `Message`. A source sends it with `MessageWriter`. Only the apply
  function of the owner drains it, through `ResMut<Messages<T>>` into a buffer of the owner.
- A `MessageReader` of a request type outside the owner is a defect: the drain removes the
  message for each other reader.
- A request for an entity with no body waits until the last call point of the next tick. Then it
  applies or it is dropped. A request for a gone entity is dropped.
- A kind is absolute or relative. An absolute kind sets a value. A relative kind reads the stored
  value at its apply: a knockback, an impulse, a teleport with relative flags, a scale.
- A source never computes a request from the stored body. A source that needs the current value
  sends a relative kind.
- A new kind comes with its first source.
- The apply sets `Rest` of each target to awake and appends the target to `Movers`. So a request
  needs no step, and the replication sends its result in the same tick.

**Order.** The order is a property of the source, not a tag on a request. A request holds no order
tag.

- Each run groups its buffer by target. The requests of one target apply in their order of
  arrival. `RequestRun` of `mcrs_minecraft_entity_key` sorts by target and arrival index.
- A source of a request is a serial system or an observer. Its place in the schedule gives the
  order of its requests. The schedule ambiguity test keeps two writers of one request type
  ordered.
- A source in the pass never sends a request. It pushes to the hit list or to a pass queue. The
  collect of that queue sorts by the key of PHY-CMP-015.
- The knockback of a hit is a field of the hit entry, so it follows the order of the hits.
- The order of two targets changes no result, because a request reads and changes only its target.

**Filters.** Each call point is a public system set of the owner crate.

- A host puts a filter system before that set. It takes `ResMut<Messages<T>>`, drains it, and
  writes back each request that it keeps or replaces.
- The hits keep their filter sets on the resource, one for each apply point: `DamageSet::PacketFilter`,
  `DamageSet::Filter` and `DamageSet::PlayerFilter`. `docs/damage.md` states which hits
  go through each set.

**Report sets.** Only a run of the apply of the hits writes `Died` and `Damaged`. Each such run
has a report set after it.

- The packet phase has `DamageSet::PacketReport`, and each run of `CommandSettle` has its own set.
- `WorldWrite` has two runs, `DamageSet::Apply` and `DamageSet::PlayerApply`, and one report set,
  `DamageSet::Report`, after both. A reader then sees all facts of the step in one place.
- A system of a report set has a run condition on its message, never on the hit list.
- A reader in several report sets keeps one `MessageCursor` in a resource of its crate. Two
  `MessageReader` instances read each fact two times.

**The outbox.** The pass appends to one `Parallel<Vec<PassEntry>>`. An entry is a crowd hit, an own
hit of DMG-ORD-002, a removal, or a `StepFact` with its feature. The drain moves the entries in key
order. The push step puts its crowd candidates in `CrowdCandidates`.

### The effects of a command

`CommandSettle` is a schedule label of `mcrs_minecraft_engine_tick`, beside `TickSet`.
`DimensionPlugin` sets it up with a single-threaded executor. `SettleSet` orders the owners in it.

- A command handler reads the world and puts its effects in the outbox of the command. An effect
  pushes a hit or sends a request. It writes no owned component.
- After a command whose outbox had an effect, `settle` runs `CommandSettle` one time.
- Each owner adds its call point system to `CommandSettle`: the hits, then their reports. So each
  kind of request keeps one apply function. An `AttributeEdit`, an `EffectEdit` and an
  `EntityTeleportRequest` need no call point, because they apply at once. **Superseded**: the body
  requests and the player requests had a call point.
- The run applies only `CommandHits`, in the order of the pushes. The hits of an attack packet
  stay in `PendingHits` for the packet phase.
- The run drains each request message, also one that another system sent after the last call
  point. The sort keeps the order on each target.
- `CommandSettle` has no gate. A command acts in a frozen game.
- After the run, `settle` reads the alive state of each player of the world again, from `Health`.
  So a selector does not find a player that an earlier command killed.
- State of an apply system that lives longer than one run is in a resource, not in a `Local`.

Some effects still apply in a later phase (open question 5). They are the spawn of `summon` and a
change across worlds. The block write of `fill` does not wait: the command runs one block turn
([RFD 65](0065-block-rules-and-placement-writes.md)).

### The health and the timers

The damage plugin owns three components, split by kind of data, so that a count is no change for a
reader of the health.

- `Health` holds the health and the absorption. `HurtTimers` holds the last amount, the damage
  cooldown and the hurt time. `Dying` holds the death time and its cause.
- `Dying` exists exactly while the health is 0 or less. The damage plugin inserts and removes it
  after each write of the health, in both directions. Two keepers do this work:
  - The insert hook of `Health` covers each insert and each replace of `Health`, for example a
    spawn, `spawn_health` and the start health. It gives the cause `NoHealth`. It keeps a `Dying`
    that is present while the health is 0 or less.
  - `follow_health` covers each write in place by the owner, which gives no hook: the apply of the
    hits, the apply of the health requests and `clamp_health`. It gives the cause `Death`.
- The dying test is `Has<Dying>`, for the pass, the AI of the mob itself and the pose. The choice of a
  target and the air of a player test `Health::has_health`, because they can run before the commands
  of a hit apply.
- The timers are counts, not end ticks. The save keeps counts (DMG-HIT-006), and a body that does
  not tick must not count.
- Each counter has one function in `mcrs_minecraft_damage`. Three systems call them, and each visits
  only the timer work list.
- `count_timers` skips a body with `MotionHold`. It has the same tick test as the pass.
- `max_health` is one function. `clamp_health` reads `AttributeChanged` and lowers the health in
  `HealthSet::Clamp`, on the server only (DMG-ATT-001).
- `HitGate` and `Defence` are values that `Defences` builds at each hit, in two stages. The gate
  reads the immunity table and `PlayerGameMode`. `Defence` reads the attributes only for a hit that
  the gate accepts. `/damage` uses the same builder.

The order of one tick follows DMG-ORD-001, DMG-DTH-003 and DMG-PLR-002:

1. The health requests, then the packet hits.
2. `count_timers` for each entity that is not a player: hurt time, damage cooldown, death time.
3. The apply of the hits of the pass.
4. `cool_players` for each player: damage cooldown.
5. The apply of the own hits of the players.
6. `count_player_timers` for each player: hurt time, death time.
7. `DamageSet::Report`.
8. The respawns with their two events, then the health requests, then `clamp_health`.

A body that is not a player and has a death time of 20 or more does no step. The pass appends its
removal before the kernel runs (PHY-ORD-019). A player is removed from its viewers when its death
time reaches 20 (PLD-DTH-002). A hit of another entity on a player applies before the decrease of
its damage cooldown in that tick (ATK-DEV-007).

**The frozen game.** `tick_runs_normally` is the freeze gate. `GameTickSystems` is the gate of the
pause of an integrated server.

- A player does both parts of its tick in a frozen tick, so `count_player_timers` has no freeze
  gate (DMG-PLR-002, CMD-TICK-012).
- `count_timers`, the AI and the pass have the freeze gate. Each count set is inside
  `GameTickSystems`.
- The freeze gate is one condition for the world. It is exact only while no entity rides another.
  With mounts, one predicate for each entity replaces it, in all three places at once.

### The motion rules

**`Steering`.** The driver of the mob owns the input.

- `decay_steering` multiplies the sideways and the forward input by `0.98` for each mob that
  ticks, also with `NoAi(true)` (PHY-INP-026). It skips a dying mob. With `NoAi(true)` it also clears the jump input
  (PHY-DEV-017).
- Then the navigation of the mob sets values. The pass reads `Steering` in each step and keeps no copy.
- The pass sets `Orientation` to the wanted rotation of `Steering`. The navigation makes the wanted
  rotation from the current `Orientation` in each step.
- The flying move control sets, clears or keeps `NoGravity`. The pass applies it (PHY-ATT-002).
- The body turn (GOAL-CTL-006) is a step of the pass after the kernel, also for a dying body. Its
  state is in `Gait`.

**The dying state (PHY-DEV-016).** A dying body does the travel step of a walker, with the gravity
of its attribute and no input. It does not read `NoGravity`, `NoAi` or `Steering`. So each dead
body falls, also a flier. `NoGravity` is one flag, as in the game, and the save keeps it.

**Attributes and effects.** A mob and a player read a movement attribute by one rule: the value of
the instance at the read, with no cache (PHY-ATT-001).

- The pass calls `MotionAttributes::of` for each living body that it steps. The value lives on the
  stack of the step.
- A mob gets the bases of its type at the spawn (ATR-BASE-003).
- `MotionAttributes` holds only what the kernels read. The walking and sneaking speeds are inputs
  of the player kernel, and the prediction log holds them in `Change::Attributes`.
- The active effects are the truth. `MotionEffects` is a value of the step. `speed`, `slowness` and
  the frozen ticks are modifiers of `movement_speed`, not effects of the kernel.
- `apply_attribute_edit` sends one `AttributeChanged` for each instance that it changed. That
  message is the one signal of a change. No dirty mask exists.
- `AttributeChanged` is a fact for each edit. Two edits of one instance in a tick send two
  messages. A reader that needs a set of instances sorts and removes the duplicates once.

**The motion row.** `motion_row` of `mcrs_minecraft_engine_entity_motion` is the one table of the
motion facts of an entity type. It gives the row at each step, and no component holds it.

- The dimensions of a row come from the type data table of `mcrs_minecraft_entity`. A row does
  not restate them.
- A living row exists only for a living type. It holds the head yaw limit of the body turn.
- The table gives no row for a player. On the client, a separate gate selects the types that the
  client steps.
- The table is not in `mcrs_minecraft_motion_state`. That crate builds without std, and the type
  data crate needs std. (Superseded: that crate uses std, because it holds `Rotation`, the
  limited form of `Look`, and the crate of `Look` needs std.)
- The zombie and the armor stand have no row in the type data table. Their motion rows hold
  their dimensions until the type data table has rows for them.
- Each kind has one owner of its lifetime. `age_items` of `mcrs_minecraft_vanilla_item_entity`
  ends an item. The row of an experience orb holds its lifetime: the pass reports the expiry, and
  `despawn_expired` of `mcrs_minecraft_engine_physics` despawns the orb.

**Bodies at rest.** The pass visits each body in each tick. `Rest` lets a body at rest skip the
kernel.

- A body is at rest only at a fixed point of each value that the pass writes. So `Rest` changes no
  result, and the state hash does not include it.
- No list of awake bodies exists. Each wake cause would have to feed such a list, and a missed
  cause stops a body for ever.
- `Rest` holds a second `BodyState`. It stays only while a bench shows a gain above the noise.

**The wake.** `wake_near_changed_blocks` wakes the resting bodies near a change of blocks. It reads
a message that implements `ChangedBlocks`. It searches the section links, so its cost follows the
changes. The box of the search uses the size in `LargestEntity` (PHY-RCH-005).

- The server wakes for `BlockPlaced` in `DomainInput`.
- The server wakes for `SectionStageChanged` after the section links move. This covers a chunk that
  loads or unloads (PHY-SKIP-002).
- The client wakes for `ColumnChange`, after the section links move and before the pass.

The client holds its columns and sections as entities, and `ClientSectionsPlugin` makes them follow
the column store. `ColumnStore` stays the only owner of the blocks. The section entities only index
and link.

**The step test.** One function, `ticked(&Ref<Age>)`, beside `Age`, tells "this body did a step in
this tick" on both sides.

- It is true when a write of `Age` is newer than the last run of the reader and `Age` holds its
  stepped bit. `Age::new` clears the bit, and only the step sets it. So an insert is never a step.
- It is right only for a reader that runs in each run of the writer of `Age`. So a reader has no
  run condition that skips such a run.
- On the client, `tick_entities` and the pass are in one set with `run_world_ticks`.
- `Age` has one writer on each side. A second writer makes the test true for a body that did not
  tick.

**Players on the server.** The pass does not step a player.

- The push step reads a player as a neighbour of a mob, so a player pushes mobs. A spectator and a
  dying player push nothing (PHY-PSH-001, PLD-DTH-006). A player whose corpse is removed is no
  neighbour.
- The plugin of a feature that moves entities adds `MotionPassPlugin`. A dimension without such a
  plugin has no pass and no push. **Superseded**: `DimPlayerPlugin` added the pass to each
  dimension, for the rows of the players. Section 9 of
  [RFD 84](0084-memory-of-idle-players.md) gives the reason.
- The server does not push a player. Only its own client does (PHY-CMP-012).
- The server stores no velocity of a player. The knockback of a player starts from zero and goes
  to the client as a packet.
- A placement request sets the `Transform`, starts a teleport and sends its packet. The source
  does not read the `Transform` back.
- A sprint stop holds the change tick that the attack packet read. It acts only when the sprint
  state did not change after it.

**The client.** The client adds the request plugins of the owner crates and the motion plugin for
the entities that it steps.

- Its receive systems write the motion components. They do not send body requests (superseded).
  An experience orb gets `OrbTarget`, and the pass moves
  it one step to the target in each tick.
- Superseded: the local player with `Body`, `Orientation` and `PlayerGait`. One local step runs
  `tick_player` and writes `Transform` and `Velocity`.
- `LocalInput` holds the keys and the wanted rotation. The input plugin merges its sources and is
  its one writer. A bot adds its own plugin in place of it.
- A look is a message with two kinds: a relative turn adds to a pending turn, and an absolute
  facing sends a rotation request. This is superseded: a rotation is a write of `Transform`.
- Superseded: the pose in `PlayerGait` and the local request. The step selection replaces a
  received pose (POSE-CLI-001).
- `give_sprint_modifier` compares the sprint state of the gait with the modifier in the instance,
  and triggers an `AttributeEdit` on a difference. It keeps no state.

**One position.** Each entity has one position component, players included. On the client,
`Transform`, `Velocity`, `OnGround` and `FallDistance` of the local player are the truth.
`LocalMotion` holds only the kernel state that no component holds. The tick system builds the
state of the kernel for each step and writes the result back. It reads the attributes and the
abilities from their components at that time. The camera reads the previous position from
`Motion`. `PreviousPosition` is removed (superseded). `Dropped` holds no position.
`StepOutcome::start` is the one start of a step.

The crosshair, the spectator view of a chest and the control socket of the client find entities
through their chunk sections. They do not see an entity in a column that is not loaded.
`LargestEntity` gives the size of a search. On the client, it also grows to the size that the entity
data gives to an entity.

### The push neighbours

The body grid of the earlier design is removed, with its crate `mcrs_minecraft_body_grid`. It was a
second spatial index beside the section links, and it copied a row for each body in each tick.

- The push step builds a `PushRow` of `mcrs_minecraft_collision_query` when it reads an entity. The
  push `push_entity` is in the same crate. No row lives longer than the step.
- Only living mobs and players are neighbours. The push step visits each section that can hold an
  entity whose box touches the box of the mob. `LargestEntity` gives the size of that range.
- An entity in a section that is not loaded is no neighbour.
- A held mob, a mob in no loaded section and a mob whose corpse is removed get no push.
- `push_entity` sorts the neighbours by key, so the order of the links changes no result.
- The push step writes the velocity after the pushes to `Shoved`, only when a push or a crowd
  occurs. The pass takes it as the velocity of the mob and wakes the mob.
- The cost of a search grows with the entities of the sections that it visits, not with the near
  cells. In one measurement on 16 threads, a tick with 1000 mobs in one section takes 0.72 ms. With
  the grid it took 0.30 ms.

### The merge of dropped items

A dropped stack is a marker `Dropped`, and `Transform` holds its position. `merge_items` of
`mcrs_minecraft_vanilla_item_entity` finds the partners of a stack through the section links. It
sorts them by key and entity. A stack in a section that is not loaded is no partner.

### The search of near entities

A placement, an attack and the target search of a mob read `NearbyEntities` of
`mcrs_minecraft_engine_entity_query`. The push step and the item merge read the same section links
through `SectionSearch` of `mcrs_minecraft_engine_section`. The box of each entity comes from its
components of this moment.

- A section holds the entities whose position is in it (`InSection`, `SectionEntities`). An entity
  above or below the world is in the edge section of its column.
- Only a section that its column lists, that is a loaded section, holds entities.
- The search visits the sections that the box touches after it grows by `LargestEntity`: half of
  its width to each side, its height downward and its depth upward.
- `LargestEntity` is the largest width, height and depth, with the scale, of the entities of the
  dimension world, players included. The depth is the part of a box below its position. It only grows. One huge entity makes each search of the world wider, but never wrong.
- The search finds only the entities that a section holds. It does not find an entity in a column
  that is not loaded.
- `mobs_near` and `of_types_near` give each entity of the sections that the grown box touches. The
  caller tests the exact box.
- Each entity is given one time. The order is the sections by x, then z, then y, and then the order
  of the links in a section. The movers of a tick are sorted before they are linked, so the order
  does not depend on the count of threads.
- A search by types reads only the type of an entity of another type.
- A link moves when a `Transform` is inserted, after the client input and after the motion pass. A
  removal of `Transform` removes the link.
- A plugin moves an entity with a teleport request or with an insert of `Transform`. The search
  finds the entity at its new place in the same tick. A spawned entity is found in the same way.
- A section that leaves the loaded stage releases its entities. A section that loads takes the
  unlinked entities of its box in `Project`, after its column lists it. The push step of that tick
  has already run, so these entities get no push until the next tick.
- Bevy removes an empty relationship target. So a section that gets its first entity or loses its
  last entity changes its archetype. The design accepts this cost.
- `NearbyEntities` does not find players through sections. It tests each one at its current
  position. The push step finds players through the sections.
- A placement ignores each entity that does not have the component `BlocksPlacement`
  ([RFD 65](0065-block-rules-and-placement-writes.md)).
- `mcrs_minecraft_engine_entity_query` is a crate because users take the motion crate without this
  query: the navigation of the mobs, and the entities of the client.

### Blocks of a side

The motion crate names one trait, `BlockSource`, for the blocks of a side. Its `lend` gives the
collision world and the physics tables, or `None` when the side has no blocks yet.

- The pass and the local step are private systems of the motion crate, generic over the source.
  The motion plugin takes the source as its type parameter.
- The server implements the source in `mcrs_minecraft_engine_physics`, over `WorldView`. The client
  implements it in `mcrs_minecraft_client_entity`, over its column store.
- `Crowding` is a resource of the server. `mcrs_minecraft_engine_physics` computes it from the game
  rules.
- The client steps only bodies that are not living. So its pass has no push, no crowd and no tick
  input. The client has no `Crowding` and no motion tick.
- The tick has one truth: `BirthClock` on the server.

### Crates

The owner crates depend in one direction.

- `mcrs_minecraft_engine_mob_attributes` is the lowest. It has no set: an edit
  applies at its trigger.
- `mcrs_minecraft_engine_damage` depends on the attribute crate. `mcrs_minecraft_engine_mob`
  depends on the damage crate.
- The motion plugin reads the damage components and `Attributes`. Neither of those crates names a
  component of the motion plugin.
- The open data of the motion stays in `mcrs_minecraft_engine_entity_motion_state`: `StepOutcome`,
  `MotionHold`, `Movers` and the system sets. `BodyRequest` is superseded.
- `Steering`, `Age` and `MotionAttributes` are types of the rules crate
  `mcrs_minecraft_motion_state`, with `Component` under its `bevy` feature.
- `EntityType` of `mcrs_minecraft_entity_type_key` is a component under its `bevy` feature.
- `Knockback` and its function are in the rules crate `mcrs_minecraft_damage`.
- Each owner crate has a request plugin and a server plugin. The client adds only the request
  plugin, and `HurtTimerCountPlugin` of the health crate for the timers of the local player.

### Extension points

A host changes the motion through the data of the game, not through a parallel mechanism.

| Lever | How |
|---|---|
| speed, step height, gravity, scale, jump strength | an `AttributeEdit` |
| the move of a mob | an order: `go` and `stop` of its `Navigation`, from a system in `MobSet::Order` or from a mind |
| the mind of one mob | `set_mind` and `clear_mind` on its commands; they win over the default mind of its type |
| the mind and the path costs of a mob type | a `KindMindPlugin` for the kind marker. For a kind without one, `set_default_mind` from an own observer. For a vanilla mob, disable its plugin or use `set_mind` |
| a position | a teleport request or an insert of `Transform`. The body request is superseded |
| a velocity, the on-ground flag, `NoGravity`, an impulse, a knockback, a rotation | a write of the component |
| a teleport of a player or a mob | the command `EntityTeleportRequest`; an observer of `EntityTeleportChange` cancels it or changes its destination `to`; an observer of `EntityTeleported` acts after it. The request for a mob alone is superseded |
| the move rules of a player (#1295) | the command `MoveRules` |
| a hit | the push function of the hit list, and a filter in the filter set of its apply point |

Each vanilla mob has its own plugin in `mcrs_minecraft_vanilla_mobs`. A plugin adds one
`KindMindPlugin<K, A>` to the server app: the kind marker `K`, the mind and the path costs.
`KindMindPlugin` is a host plugin. It adds to each dimension world a private half, which adds
`MobAiPlugin<A>`. A second `MobAiPlugin<A>` in one world does nothing. `MobAiPlugin<A>` runs the
mind type `A` and does not know an entity type. The order of the first additions is the order of
the think systems. A mob gets the mind when it gets its kind, and the path costs when it gets its
`Navigation`, if it has no table then. Thus a table that a plugin gives the mob when it appears
wins. Each mind type states its panic causes in `MobAi::PANIC_CAUSES`, so two kinds with one mind
type cannot disagree. The group `VanillaMobsPlugins` is in `mcrs_minecraft_server`, which owns
the composition of the server. Another server adds the mob plugins that it wants. The goals are
in `mcrs_minecraft_vanilla_mob_goals`, which needs no Bevy, so a plugin with its own mob uses them
without the vanilla mobs.

This replaces the claim order between the AI plugins of one type. The name of a
`KindMindPlugin` depends only on its kind, so the app panics on a second one. An own observer
that calls `set_default_mind` is for a kind without a `KindMindPlugin`: the order of two default
minds for one kind is not defined. To give a vanilla mob another mind, disable its plugin and add
a `KindMindPlugin`. `set_mind` always wins over a default mind.

`MoveRules` holds a speed factor from 0 to 1, a sprint rule and a jump rule (free, forced or
blocked), and an optional pose. The default is the game. It is a field of the input of the
player kernel, so the prediction log replays it. The game has no packet for it: the value comes
only from a channel of the host.

A planned feature follows these rules:

- A feature never takes mutable access to an owned component. A missing request kind comes to the
  owner crate with the feature.
- `Air` is a component that `HurtTimerCountPlugin` of the health crate gives to each `Player`. The
  respawn of a player resets it. A mob gets it together with its air step and the maximum of its type (ENV-AIR-001). The air step pushes the drowning hit.
- A hit of the base entity tick of a player is written in `DamageSet::PlayerCollect` and applies in
  `DamageSet::PlayerApply`.
- A hit of the base entity tick of an entity that is not a player gets one more run of the apply of
  the hits, before the pass. That run has its own report set.
- The fluid contact has one place for each entity and one writer crate for each kind of entity.
  The damage plugin names no component of the motion plugin. Its shape follows the one position.
- Footstep, swim and splash facts are the message `StepFact`. The pass, the player motion plugin
  and the local step each send it for their bodies.
- The fall distance of a server player is `FallDistance`. The owned component is superseded.
- The last hit by a player is a field of `HitRecord`.
- The equipment is a source of `AttributeEdit`.
- A sound, a particle or an award goes through the one request message of its domain.

### Budget and checks

The bench scenes are in `mcrs_minecraft_engine_physics_fixtures` and the benches of
`mcrs_minecraft_engine_physics`: spread, pens, at rest, and at rest with input. Each mob has
attribute modifiers of `gravity`, `scale` and `step_height`.

1. The median tick of each scene is at most 10 ms on 8 threads, on an Apple M4 Max.
2. A test with a counting allocator shows zero allocations in a steady tick of 10,000 mobs.
3. A test runs the spread scene and the pens scene for 200 ticks on 8 threads. The state of each
   scene matches its golden hash bit for bit.

The state hash holds only truth: `EntityUuid`, the motion components, the input of `Steering`,
`Gait`, `NoGravity`, `NoAi`, `Age`, and the health components. `Rest`, `StepOutcome` and
the attribute values are not in it. A `refactor` commit leaves each golden as it is.

### The owner check

Superseded: the lint driver of the repository was removed, and no automatic check holds this rule.

The lint `component-owner` of `mcrs_lint` holds the owner rule. It reads each system through the
compiler, because a type alias or a derived system parameter hides an access from a text scan.

- A tracked list has one line for each type: the crates that can write it. `Age` has two crates,
  by side. The `Transform` has two, by entity.
- A public system parameter of an owner crate with mutable access to an owned component fails.
- A request message has three roles: the owner drains, a source sends, a named filter observes. A
  `MessageReader` of a request type outside the owner fails.
- A pull request only removes lines from the list. A new line needs the maintainer.

## What this RFD replaces in `docs/physics-architecture.md`

| Section | Fate |
|---|---|
| 0, 1, 2 (rows of the pass), 3.1 to 3.4, 3.7, 3.9, 6, 9, 10 | replaced by this RFD |
| 3.5, 3.6, 3.8, the dependency counters of 3.9 | dropped: no code exists |
| 4 Keys | replaced by PHY-CMP-013 and section "The write queue" |
| 5 AI | replaced by `docs/spec/entity-ai-timing.md` |
| 7.1 to 7.3 | dropped with the cells |
| 7.4, 7.5, 8, 15 | not replaced; each becomes an issue before the file goes |

## Specification edits

The design needs these edits:

- PHY-CMP-018 loses its pre-pass of collider groups.
- PHY-CMP-019 and PHY-DEV-008 lose the push cap. The game has no such cap.
- PHY-ORD-010 and AIT-LAG-013 lose the exact-parity mode.
- PHY-CMP-015 and PHY-CMP-021 lose the text about cells.
- `entity-damage.md` states that the counts of the timers stop for an entity that does not tick.

## Options not chosen

- **Keep the incremental upkeep.** It visits every slot in each tick, so it gains no order.
- **A sequential pass in key order.** It removes the staggered push (PHY-CMP-027). Determination 1.
- **A table of rows that the kernel reads.** Determination 8.
- **Messages from inside the pass.** `MessageWriter` does not work in `par_iter_mut`.
- **`StepOutcome` as a message.** It would carry 100,000 entries in each tick.
- **A `hover` output apart from `NoGravity`.** The save and `/data get` then differ from the game.
- **A dead body as in the game.** The maintainer ruled that each dead body falls.
- **One writer in each phase.** The owner then is a fact of the schedule, not of the type.
- **Exactly one writing system, with a read function for waiting requests.** A plain query then
  reads a wrong value with no error.
- **End ticks for the timers.** A body that does not tick still counts, and the save keeps counts.
- **A stored `Defence`.** It needs a refresh path for each of its three sources.
- **Copies for the local player: a position or an attribute in `LocalMotion`, a second `Sprint`,
  a last sent modifier.** Each needs a system that keeps it current.
- **A wanted rotation that follows `Changed<Orientation>`.** It cannot tell a step from a request.
- **A position after the step in `StepOutcome`, or a `MotionKind`.** Each is a stored copy.
- **`Mob::kind` and `Mob::uuid` beside `EntityType` and `EntityUuid`.** Two places for one fact.
- **Public step parameters.** Another crate could then run a step at a wrong place.
- **An absolute request replaces the earlier one of its kind.** It loses a relative write between.
- **Generic wrappers or a macro for the owned components.** A plain type is the same guard.
- **`Died` with no position.** The position of a death is a fact of one instant.
- **The hit of a command waits for the packet phase.** Determination 11.
- **A public apply function over `&mut World` for each owner.** No filter or report set sees it.
- **A stamp in `StepOutcome` as the step test.** A render crate cannot name it.
- **A sort only at the call point of `WorldWrite`.** A late request then applies in schedule order.
- **A list of awake bodies.** It does not lower the order, and each wake cause must feed it.
- **The hit list as a message.** It gains nothing: the push function must stay for the sequence.
- **A dirty mask beside `AttributeChanged`.** Two signals for one fact.
- **One `Vitals` component.** Each count is then a change for each reader of the health.
- **A stored velocity of a server player.** A knockback of a player needs only a packet.
- **Move rules as attribute modifiers.** The server replaces the modifiers of the client.
- **Packet hits after the pass.** They then apply one tick of motion later than ATK-ORD-002.

## Risks

- The split adds query columns to the pass, which can cost cache misses.
- The apply of the requests is serial. A tick with many requests, such as a large explosion, pays
  on one thread.
- A command is not guarded by type. The owner check covers a second writer of `Steering`.
- A message that no system drains is dropped after two updates. So no call point has a run
  condition that can skip a tick with a request.
- A pen scene with many hits pays the gate and copies candidate keys for each hit.
- The review holds these rules, which no type can hold:
  - a source never sends an absolute request that it computed from a body that it read;
  - two unordered systems never send requests of one type. The schedule ambiguity test of the
    server holds this for the main app and the dimension app. On the client, each source of a
    request is an observer of a packet, so the packet order gives the order. Ambiguity detection
    does not see observers, so this point stays with the review on the client;
  - a hit source pushes after each system that moves its target;
  - a reader of `ticked` has no run condition of its own;
  - a reader in two report sets reads through one cursor.
- The freeze gate is wrong for a passenger tree that holds a player, once mounts exist.
- Many entities in one section make each search of that section visit all of them. One huge entity
  makes each search of the world wider.

## Open questions

1. **The full visit of bodies at rest.** The full visit does not meet the rule "work in proportion
   to change". The maintainer decides an exception after the two scenes at rest are measured.
2. **The fluid contact of a player that does not move.** For the spec author: does the contact
   change in a tick in which a block changes at the player?
3. **The equipment modifiers after a reset of the attributes.** Either the equipment source reads
   the reset edit, or the sender of that edit sends the slot changes again. A test of a respawn in
   armor decides.
4. **The owner of the arm swing of the client.** One swing component for both views of the client
   has no issue yet.
5. **The effects of a command that wait.** The spawn of `summon`, a
   change across worlds, and a command from another world. Each needs an issue. The spawn comes
   first.
6. **The readers of a death by a command.** For the spec author: do the drops of a death exist
   before the next command of the same tick?
7. **The run condition of `publish_motion`.** For the maintainer. With `ticked` as the one step
   test, the system must run in each run of the pass. An early return costs one run in an idle
   tick.
8. **The position component of a server player.** Superseded: a server player has `Transform`,
   `OnGround` and `FallDistance`. The shape of its fluid contact is open.
9. **The client entity ids.** A client entity needs the components `EntityUuid` and `EntityType`
   in place of the fields of `ClientEntity`. Then the pass has one system for both sides.
10. **The spawn functions that replace.** `spawn_health` and `spawn_attributes` insert their
    components and replace a value that is present. The client packets, the mob spawn, the save
    and the test scenes give values after the start health. With `insert_if_new`, these values
    are lost. Each caller needs a request kind of the owner, or the function stays. The maintainer
    decides.
11. **The persisted form of the health.** A persisted form maps one component and reads no other
    component. The save of the health holds `Health`, `HurtTimers` and `Dying`, and the load
    limits the health to the maximum of `Attributes`. A missing health in a save keeps the
    current health. So the codec stays in the save plugin of the player and calls
    `spawn_health`. A form of the owner needs a form over a group of components, or a restore
    request of the damage plugin. The maintainer decides.
12. **The hook of the timer work list.** The insert hook of `HurtTimers` adds the entity to
    `TimerWork` only when the resource exists. `spawn_health` is public, and a host without a
    plugin of the damage crate can call it. A hook has no plugin to require, so the guard stays.
13. **The readers of `Attributes` on the client and in the vanilla crates.** The readers of the
    local player and the readers in the vanilla crates still take `Option<&Attributes>` with a
    default. Each needs a check that its population always has `Attributes`.

## What would reopen this

- A bench where the search of the push neighbours makes the tick miss the budget.
- A bench where the split components make the pass miss the budget at 100,000 mobs.
- A split of one dimension into shards.

## References

- RFD 1: Requests for Discussion.
- RFD 2: Mission, principles and values.
- RFD 27: Cut the physics kernel into eight crates.
- RFD 51: Crate boundaries.
- RFD 57: Entity replication inside the dimension world.
- `docs/damage.md`.
- `docs/spec/entity-physics.md`, `docs/spec/entity-damage.md`, `docs/spec/entity-ai-timing.md`,
  `docs/spec/player-attack.md`.

## Notes

2026-12-26: RFD 84 supersedes a part of this RFD. The body grid no longer exists in each tick.
A tick builds it only when the dimension has a living body that is not a player. Another tick
releases the grid and its buffers. The bound on allocations in section "The body grid" holds only
while the grid exists.

2026-12-28: the section links are the one spatial index of entities. This supersedes the body grid,
the rebuild and the part of RFD 84 about the grid. The sections "The push neighbours" and "The
merge of dropped items" give the design.

2026-12-30: one request moves a player and a mob. This supersedes the request for a mob alone, the
separate event of a player and the call point of the player requests. Section "One teleport
request" gives the design.
