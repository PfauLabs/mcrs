# RFD 65: Block rules and placement writes

- Authors: andreypfau
- State: discussion
- Labels: block, simulation, ecs, architecture

This RFD records how a placement becomes a block write, the order in which the kernel applies the
block writes of one tick, and the owner of the baked block rules. Read it before you change
`mcrs_minecraft_engine_block`, `mcrs_minecraft_engine_block_update`, `mcrs_minecraft_simulation` or
the placement plugin of the vanilla layer. `docs/spec/block-placing.md` (PLC-ORD-002, PLC-TCK-001,
PLC-TCK-004, PLC-TCK-005, PLC-TCK-007) and `docs/spec/block-connections.md` (CON-RUN-001, CON-RUN-006) state the behaviour. This RFD
holds the reasons.

The maintainer decided these points:

- A placement is its own input of the kernel. The kernel runs every step of the target and the placed
  state at the turn of the request, and it reports the result.
- Each placement and each break of a player completes with its cascade before the server handles the
  next packet of the dimension.
- The kernel has one turn for each player action and one block tick for each server tick.
- The phase of the tick gives the game time of a turn. The caller of a turn states no time.
- A fall starts in the tick of its request, just after the block tick.
- The kind of an entity states if its body stops a placement. A plugin can change that.
- An explosion or a plugin can break a block with no player.
- The kernel completes the cascade of each write before the next write.
- The overlay of pending writes serves the break systems only (superseded, see below).
- The engine block simulation plugin owns the bake of the block rules (superseded, see below).
- The bake stays per dimension (superseded, see below).

[RFD 6](0006-host-dimension-boundary.md), section "Baked tables", supersedes the last two points.
The host now bakes the tables once, and the dimensions share them.

## Problem

A break request and a placement request can arrive in the same tick. The game completes each
request with its cascades before the next request starts (PLC-TCK-001). mcrs runs the break systems
before the placement systems. Both send their writes to the kernel of the dimension, and the kernel
applies them later in the tick. These defects followed:

- A placement read the world as it was before the breaks of the same tick. It refused a target that
  a break of the same tick makes air, and it read the old neighbours.
- The placement system calculated the placed state, connections included, when it ran. A cascade of
  an earlier break then changed a neighbour, and the placed block kept the old connections. Experiment
  E13 of `block-connections.md` shows the state that the game gives (PLC-TCK-002).
- The kind "placement" was a bit in the update flags. These flags mirror the bits of the game. An extra
  bit changes the meaning of the value for each reader.
- The vanilla layer baked the rules and the drops, and it baked them again when the registry snapshot
  changed. The engine derived the random tick index from the rules only once, so the index did not
  follow a new bake. The bake, the rebuild and the derived tables had two owners in two layers.

## Decisions

### Each player action runs before the next packet

The turn of a placement or a break request is the handling of its packet. `apply_blocks` of
`BlockCommandsExt` in `mcrs_minecraft_engine_block` queues one command, and that command is the turn. It
takes one `BlockTurn`: `Break`, `Place` or `Write`. A dig that finishes in a tick uses the same command
at its own turn, in `TickSet::ClientInput`. `/fill` uses `Write` with its list of positions. One turn does
these steps:

1. It gives the action to the kernel. The kernel applies the writes, the placement or the break with
   the cascades.
2. For a break, it sends the effects and rolls the drops from the outcome of the kernel. A loot
   condition reads both halves of a door or a plant as they were before the break. The output of the
   kernel holds the old state of each written position, so the roll needs no copy of the world.
   "One break contract" states who gets the effects.
3. It removes each replaced block entity.
4. It sends `BlockPlaced` and the drops of the cascades.
5. For a break that changed the world, it writes the message `BlockDropsRolled` for each block that can
   drop, and it triggers the event `BlockBroken`. A break that changed nothing has no event and no
   drops. "Block drops work like mob drops" states how the stacks reach the world.
6. It gives a `TurnReport` or a `TurnError` to the answer system of the caller, when there is one.

One turn is one registered Bevy system, `take_turn`. The block tick is another system. Both use the
same stepper of the kernel and the same hand-off of its output.

An observer of `BlockBroken` can queue a turn, for example to break the rest of a tree. That turn runs
at once, and its caller gets the result at once. Its own `BlockBroken` waits in the queue
`BrokenBlocks` until the current event ends. So a chain of 1000 breaks does not nest, and it does not
use the stack. All these events run before the next packet.

### Block drops work like mob drops

**Supersedes** the field `drops` of `BlockBroken` and the message `ItemDropped`.

The engine rolls the drops and writes `BlockDropsRolled`, one for each block that can drop: a block
that a turn breaks, and a block that the simulation destroys. The list of stacks can be empty. The engine makes no item motion. The vanilla
item entity plugin spawns the stack entities and queues the command `ReleaseDrops`. The command
triggers the event `BlockDestroyDrops`, and then launches the stacks that the event still holds. The
list of the event, `DropStacks`, remembers each stack that was in it. The command despawns a removed
stack that no slot and no place in the world took. A mob death uses the same command and the same list
with `MobDeathDrops`, and so does a falling block with `FallingBlockDrops`. Only the command makes a
`DropStacks`, so an observer cannot replace a list and lose its record.

The plugin reads the message in `TickSet::Decide`, before the item motion of `TickSet::Simulate`. A
block that a turn breaks before that phase drops in the same tick. The items of a block that loses its support in such a break come
before the items of the broken block (BRK-LOOT-003). A block that the simulation destroys in
`BlockSimulationSet` gets its item entity in the next tick.

An earlier version had the drops in `BlockBroken` and one message for each stack. A block that the
simulation destroyed had no event, so a plugin could not change its drops.

The write and its application are one operation. An earlier version of this section had a message for
the write and a public command `run_block_ingress` that applied it. A caller that did not queue the
command got no error, and its write moved to the end of the tick.

Two breaks at one position in one tick must not roll the same drops. So the seed of the drops holds the
number of the turn. The dimension counts its turns, and no change of the game time resets the count.
The block tick has the number 0.

The block tick runs once in each server tick, in `TickSet::WorldWrite`: the scheduled block ticks,
the fluid ticks, the random ticks and the block events. It sends one broadcast of the changed blocks
for the tick.

The phase of the tick gives the game time of a turn. The game time advances at the start of the tick.
`BlockSimulation` stores it there, and each turn reads the stored value:

| Turn | It runs | Its game time |
|---|---|---|
| a packet, a command of a player or of the console | before the tick | the game time of the previous tick |
| a delayed dig, a landing, a start of a fall, a turn of a plugin system | in the tick | the current game time |

A scheduled tick with the delay `d` is due at the time of the turn plus `d`
(`block-simulation.md`, SIM-TICK-003). Thus a tick that a packet schedules with a delay of 1 runs in the
same server tick. A tick that a delayed dig schedules with a delay of 1 runs in the next server tick.
The game gives the same due times (BRK-TCK-001, BRK-SRV-009, FBK-LND-004).

**Superseded**: each turn had the time of the last block tick. That time is correct for a packet and for
a command. It is wrong for a turn that runs in the tick, before the block tick. A delayed dig and a
landing are such turns. Each tick that they scheduled came one tick early.

The caller states no time, because a caller can state a wrong one. In a frozen world the game time does
not advance, so the two values are equal. A frozen world needs no special case.

The reasons:

- The game completes each request with its cascades before the next request (PLC-TCK-001,
  BRK-TCK-001). One turn for each action gives this order with no second model of the world.
- The order is the order of the packets. Breaks and placements need no shared sequence number.
- Each later read, such as the next packet or a dig, reads the world. No reader needs an overlay.
- The item of a placement changes with the result of its turn (PLC-TCK-007), so no item returns.

One placement costs about 2.4 us and one break about 1.6 us, from the packet to the broadcast. The
earlier batch took 1.8 us and 1.3 us. With 2000 players in the dimension, a placement costs 4.4 us
more, because it tests the position of each player. Each number is the minimum of 5 runs on a busy
machine, and the runs differed by up to 2 times. The measurement used an Apple M4 Max and a release
build without link-time optimization, with no sockets and no mobs.

### A placement is an input of the kernel

The kernel message `Set` carries one `WriteKind`, defined in `mcrs_minecraft_block_behaviour`. The
kinds are `Set` and `Adapt`. A placement and a break are not messages. The kernel runs on an `Env`:
the facts, the behaviour, the order and the limits. `Env` has these methods:

- `step` and `random_step` run the phases of the block tick.
- `write_cells` applies a `CellWrite` list. It reads the list of the caller, so a large fill makes no
  copy as messages.
- `place` applies one `PlaceWrite`. Only this method reads the bodies in the way. The `PlaceWrite`
  has the `PlaceRequest`, the UUID of the placer and the box of the placer at the turn.
- `break_block` breaks one block with its other half.

The update flags keep only the bits of the game.

The facts are one dense table, `BlockFacts` of `mcrs_minecraft_block_behaviour`, with one row for
each state: the block, the fluid, the flags, the wire sides, the block of the fluid and the collision
boxes. Equal rows share one entry. The host bakes the table with the behaviour, in `BlockRules`, once
for all dimensions. A trait for the facts had one production implementation, so the kernel has no type
parameter for them. A test and a bench build the same table from their own rows.

`Adapt { listed }` is a set without `strict` (CON-RUN-001). `listed` is a `PropertySet` of
`mcrs_minecraft_block`: a bitset over the property indices of the block, so it names no wall side.
Each listed property keeps the value of the command. The kernel calculates each other calculated
property from the neighbours. That calculation does not read a listed calculated property, so wall
`up` comes from the calculated sides. It reads the listed properties that are not calculated, such as
`facing` of a gate. The placed state of a placement goes through the same calculation as an `Adapt` with an empty set,
followed by the support test (CON-RUN-006).

`BlockBehaviour::place` and `BlockBehaviour::adapt_state` are two hooks. The vanilla implementation
calls one function of the connections for both, so a placement and an `Adapt` with an empty set give
the same connections. A block rule of another type must keep the two hooks consistent.

The command `/fill` without `strict` produces `Adapt`. It builds `listed` from the properties that
the command text names, through `BlockProperties::index_of`. A position that the mode `hollow`
empties is an `Adapt` with an empty set. The kernel keeps the position of each `Adapt` that changed a
state. At the end of `write_cells`, it makes the neighbour updates and the comparator updates of
these positions, in the order of the writes. One command is one turn, so these updates run after all
writes of the command. A command with `strict` sends `Set` with the flags of CMD-FILL-007.

An `Adapt` reads a neighbour in an unloaded section as air. The game loads the column first and reads
its blocks (CMD-FILL-008). The kernel cannot load a column, so a neighbour that the game would read as
a block can differ from air.

The command answers in the answer system of its turn. It reads the number of changed positions from the
`TurnReport` and sends the reply (CMD-FILL-005, CMD-FILL-006). The result of the handler is 0, because the count is not known when the
handler returns.

After the write, the normal shape updates run. A neighbour that changes sends a shape update back,
and that update calculates the side to P again, also when the command listed that side. A `strict`
set calculates nothing and sends no shape update.

### One placement contract

`BlockBehaviour::place` takes the `PlaceRequest` and a read that returns a `Result`. It returns
`Placement { target, state, additional }`, or a `WriteRefusal`. The request holds the clicked position, the face,
the cursor, the look, the sneak and the state that the held item places. The vanilla hook runs, in the
order of PLC-ORD-001:

- step 10: the target position, with the replaceable test at the clicked position and at the
  adjacent position;
- step 12: the state from the item and the click, with the connections of the target;
- step 13: the support test, which reads the target as the new state.

For a door, bed or tall plant, the hook checks that the second position is replaceable and returns
a `PlacedCell { pos, state }` in `additional` (PLC-PRT-001 to PLC-PRT-004). A placement can also
change an existing neighbour, as when chests join (PLC-PRT-006). A single-cell placement sets
`additional` to `None`. Door hinges follow PLC-PRT-005.
Step 14 tests only the target shape against the placer and the other blockers (PLC-ENT-004).
Step 15 checks write access to every section involved before either part changes.

Both cells enter the volume before either sends neighbour updates (PLC-PRT-007). Each changed cell adds one
to `changed_writes`. An unchanged cell sends no updates. If the second write fails, the kernel
restores the first cell before reporting the refusal. The turn consumes one item whenever at least
one cell changed.

- The hook reads every position that it needs, in a set that does not depend on the results
  (PLC-LOD-001). A read that fails refuses the placement with `Unloaded`.
- The placed state comes from tables that `BlockPlacing` of `mcrs_minecraft_block_support` bakes
  from the definitions: one row for each state and one row for each block. The tick reads no
  property by its name.
- The default hook refuses with `NotPlaceable`. A kernel with the inert rules has no replaceable test
  and no placed state, so it cannot place a block. The refusal gives the refresh, and the item stays
  (PLC-TCK-007).
- A refused placement gives `first_refusal`. A refused `Set` or `Adapt` also counts in `refused_sets`.

The reasons:

- The target, the connections and the support of a placed block depend on the world after the turns of
  the earlier requests and their cascades. Only the kernel sees that world.
- A placement system that calculates the target or the final state must run the cascades of the
  earlier writes itself. That is a second kernel.
- A bit for a concept of mcrs in a value that mirrors the game makes each reader mask it.

The turn of an action holds the writes of that action only.

The earlier text ordered the breaks of a tick before the placements of the tick. **Superseded** by the
section "Each player action runs before the next packet".

### Placement checks and the write outcome

The steps of PLC-ORD-001 have two places. Both run at the turn of the request (PLC-ORD-002):

- `BlockPlacePlugin` of `mcrs_minecraft_vanilla_block_place` runs the steps that need no target: the
  reach, the cursor, the clicked height, an open teleport, the held item, the block item, the game
  mode and the operator blocks. In adventure mode it also runs the test of `minecraft:can_place_on`
  against the clicked block.
- The kernel runs steps 10 and 12 to 15 through `BlockBehaviour::place`.

The trait `Occupants` of `mcrs_minecraft_collision_query` returns the boxes of the blockers that overlap a
box, except the body with the UUID that the caller names. The kernel first tests the box of the placer
from the request (PLC-TCK-004) and then asks for the other blockers. A kernel without entities takes
`NoEntities`. The engine gives `NearbyEntities` of `mcrs_minecraft_engine_entity_query`, which reads the current
boxes of the bodies with the component `BlocksPlacement` ([RFD 58](0058-entity-physics-pass.md)). The
component alone decides for a player, a mob and each other body. A spectator and a marker armor stand
never stop a placement.

`BlocksPlacement` of `mcrs_minecraft_entity_kind` states that a body stops a placement (PLC-ENT-001). The
description of each entity kind gives the component: each living entity, players included, the falling
block and primed TNT have it. The server has no boats, no minecarts and no end crystals. Each of these kinds gets the
component in the change that adds the kind. A plugin can add the component to an entity or remove it.

The reason: a list of kinds in the query of the engine is behaviour of the game in the wrong layer. A
plugin with its own kind of entity cannot add a row to that list.

The kernel counts the writes of its input that changed a block, and it keeps the first refusal. Both are
fields of `StepReport`. The reasons of a refusal are `Unloaded`, `OutsideWorld`, `NotWritable` (the
section is readable but this shard does not write it), `NotPlaceable`, `Unsupported` and `Obstructed`.
The turn gives one of these results:

- `Ok(TurnReport { changed })`: the number of positions that the action itself changed. The cascade is
  not in this number. The number is 0 when the world already had the state.
- `Err(TurnError::Refused(reason))`: the action changed nothing, and the kernel refused a write.
- `Err(TurnError::NotRun(reason))`: no block simulation ran. `NotRun` names the reason, for example
  `NoSimulation` or `RulesNotReady`. The log gets one warning for each reason and world, except for
  `PlayerLeft`.

The plugin has one observer of `UseItemOnRequest`. These steps run for one request:

1. The observer checks the request. A request that passes queues the turn, with the answer system.
2. The answer reads the result. For a changed block, it triggers the swing and takes one item from the held
   stack outside creative mode. It also sends the message of PLC-HGT-004 when its conditions are true.
   In each case it then sends the refresh, with the states of the world after the turn and its cascades
   (PLC-TCK-005).

A request that the observer refuses gets the same refresh from the observer, with no turn. The engine sends the acknowledgement of each
request.

The reasons:

- Each step of the target and the placed state gives the result of the game only in the world at the
  turn. The kernel owns those steps.
- The other steps read the request, the placer and the clicked block. A refusal there sends no
  request.
- The item changes only with the result, so a refused request keeps its item.
- A turn returns its own result, so a writer needs no id to find its result among the results of other
  writers.

**Superseded** by the section "Each player action runs before the next packet": the earlier text took
the item when the packet arrived and returned it after a refusal. It gave the answer in
`TickSet::WorldWrite`, after all requests of the tick, and it ordered that answer after the answer of
the fill command.

### One break contract

`Env::break_block` takes a position and, for a dig that ends later, the expected state. The break does
nothing when the block is another one. The method does these steps:

1. It reads the block.
2. It asks the hook `BlockBehaviour::other_part` for the other half of a door, a bed or a tall plant
   (BRK-PRT-001). The default hook returns no part.
3. It calculates the state that each part leaves: the block of its fluid, or air (BRK-ACK-003). Water
   and lava leave themselves, except the levels 9 to 15, which leave level 8 (BRK-ACK-004, BRK-ACK-005). This
   is the rule of a block that loses its support, so the kernel has one function for both.
4. It writes the part that is not the main part, and then the main part.

The kernel puts `Broken` in its output: the two parts with their old states and the states that they
leave. The effects, the drops and `BlockBroken` come from this value.

The field `breaker` of `BlockBreak` and of `BlockBroken` is an `Option<Entity>`. An explosion or a
plugin breaks a block with no player, and the value is then `None`. With a breaker, each other near
viewer gets the effect, because the client of the breaker makes its own effect (BRK-BRK-004). With no
breaker, each near viewer gets the effect.

The vanilla hook reads
`BlockParts` of `mcrs_minecraft_block_support`, one row for each state, so the turn reads no property
by its name.

The reason: which blocks have two halves is behaviour of the game. In the engine, that rule applied to
each block with the property `half`, also when a plugin had replaced the block rules.

### A falling block is a turn

The start and the landing of a falling block each take a turn of `apply_blocks`. The turns run in the
order of the positions. Both run in the tick, so both have the current game time.

**The start.** A fall starts in the tick of its request, just after the block tick. The set
`FallingBlockSet::StartReview` is there, so a plugin can cancel the start. The start reads the cell at its
turn. The fall starts only when the cell still holds the state of the request. A later scheduled tick of
the same block tick, or a review system, can change the cell first.

**The landing.** A landing reads the world at its turn. When an earlier landing filled the
cell, the plugin decides the landing again from the world. When the world refuses the write, the falling
block gives the item of FBK-LND-006. Without this rule, the block is lost: the entity is gone and no cell
holds the block.

An earlier version sent the message `BlockSetRequest`, and the next block tick applied it. Two defects
followed:

- The second landing on one cell had to imitate the write of the first one.
- A start ran in the tick after its request, so each scheduled tick after it came one tick late. A
  column of sand falls 2 ticks apart (FBK-SPN-001). A landing did not have this defect. It ran before the
  block tick of the same server tick, so that block tick applied its write at the correct game time.

The message is gone, so `apply_blocks` is the only way to write a block from a system.

### The cascade of each write completes before the next write

The kernel applies one write with its shape updates and its neighbour updates. Then it applies the
next write. This is the semantics of one set outside a chain in the game (`block-simulation.md`,
SIM-NBR-003). The result of a write then does not depend on the writes after it in the same tick.

### The overlay of pending writes serves the breaks

**Superseded** by the section "Each player action runs before the next packet". A write is in the
world before the next reader, so the overlay is removed. The text below records the earlier decision
and its reasons.

`PendingWrites` in `mcrs_minecraft_engine_block` holds the direct writes of the break systems in the
tick. `BlockWrites` is its one public handle. A placement records nothing in it. These are the
properties of the overlay:

- It holds only the direct writes, never a cascade.
- It holds only loaded positions. A write never makes an unloaded position readable (PLC-LOD-001).
- A command such as `/fill` does not record its writes. The order of a command and a placement in one
  tick is open (`block-placing.md`, U15).
- `BlockBreakPlugin` owns it and clears it after the block simulation of the tick.

The overlay stays because a break still reads the world at the handling: the state that it hits,
the other part of a door or a bed, the dig rate and the old state of the level event. The drops and
`BlockBroken` come from these reads.

### The engine owns the bake

**Superseded** by [RFD 6](0006-host-dimension-boundary.md), section "Baked tables".
`BlockTablesPlugin` now owns the bake, and `BlockSimulationPlugin` bakes nothing. The text below
records the earlier decision and its reasons.

`BlockSimulationPlugin` holds two `fn` pointers and inserts them as the `BlockBake` resource: one
bakes the rules and one bakes the drops. The
plugin bakes the rules and the drops. It bakes the rules again when the blocks or the registries
change. It bakes the drops again when these change or when the item table changes, and then it derives the tick tables, for example the random tick index, again. The
vanilla layer names its rule type once.

The bake, the rebuild and the derived tables are one materialization, so they get one owner. A stored
callback is a `fn` pointer, as the rules of `CLAUDE.md` ask.

### The bake stays per dimension

**Superseded** by [RFD 6](0006-host-dimension-boundary.md), section "Baked tables". The text
below records the earlier decision and its reasons.

Each dimension sub-app bakes its own rules. The baked rules are derived state with one owner in each
world, as `FallingBlockRules` already are. `DimInput` stays without a type parameter.

The facts:

- The registry snapshot reaches a dimension as `DimInput.registries` in each tick. It also reaches
  the dimension at build, through `extract_registries` and `copy_host_resources`.
- A bake in the main app can use only the copy of the build time. That copy is stale after a later
  snapshot. The other way is a new field of `DimInput`. A field cannot name the rule type of a plugin
  without a generic parameter or an erased value, and the library rules forbid `dyn` and `Any`.
- `Versioned` already shares its snapshot through an `Arc`. A shared pointer for the baked rules
  would add a second owner of shared data, and the rule "no shared ownership" forbids it.
- A copy of the rules costs about 1 to 2 MB. The bake runs at the build of a dimension and at each
  change of the snapshot. The rebuilds of dimensions run in parallel, each in its own sub-app.

Tens of dimensions and a runtime `/reload` are expected. The cost of the per-dimension bake then
grows with the count of dimensions, and a reload bakes in each dimension at the same time.

The next step is a general mechanism for derived plugin data that crosses into dimensions. The main
app bakes the data off the tick, and a dimension applies it at the start of a tick. The mechanism
also covers the falling-block rules, the loot and the heightmap predicates. It is a separate design.
The bake in each dimension stays until that design lands.

The bake does not fail. Without registries, the bake of the rules returns tables in which every state
is inert. A rebuild inserts the rules only when they differ from the stored rules, so
`Changed<BlockRules<B>>` fires on a real change. The bake functions are a `BlockBake` resource that
`BlockSimulationPlugin` inserts.

## Open questions

1. **For the owner: the first tick of a falling block.** The game starts a fall inside the scheduled tick,
   and the falling block takes its first tick in the same server tick (FBK-SPN-001). In mcrs, the motion
   pass runs before the block tick. Thus a falling block takes its first tick in the next server tick. It
   lands one tick later than in the game. The alternatives are a first tick of the new
   falling block just after its start, or an accepted deviation. `falling-block.md`, D3, records the
   difference.
2. **For the owner: a column of gravity blocks that is placed at once.** In the game, the scheduled ticks of
   the blocks run in one block tick. Each one reads the cell that the block below left. The full
   column starts in one tick. In mcrs, each start waits for the end of the block tick, so the blocks start
   2 ticks apart. The alternative is an effect that the block rule emits and the kernel applies inside
   the scheduled tick.
3. **For the owner: a turn of a dig or of a landing before the block tick.** In the game, both run after the
   block tick of their server tick. The due times are equal. Only a scheduled tick of the same server
   tick sees the difference. Recommended answer: accept it (BRK-SRV-009, FBK-LND-004).

## Rejected options

- The caller states the game time of its turn. The phase already fixes the time, so a second statement can
  only be equal or wrong.
- A placement bit in the update flags. The flags mirror the game; see "A placement is an input of the kernel".
- The placement system calculates the final state and sends a plain set. The state misses the cascades
  of the earlier writes (PLC-TCK-002).
- The overlay holds the cascades too. The overlay then runs the kernel a second time, outside the
  kernel.
- One turn for all player actions of a tick. A later packet then reads the world before the earlier
  requests, and it needs an overlay again.
- The plugin selects the target and the kernel compares it with the target at the write. A request
  after an earlier request of the tick then refuses where the game places the block at the next
  position (PLC-TCK-001).
- A second queue for placements that the kernel applies after all sets. It needs its own order rule.
- The kernel applies all writes first and all cascades after them. The game completes each request
  with its cascades. Two writes with a common neighbour then give a different end state.
- One bake in the main app that the dimensions share: through a generic `DimInput`, through type
  erasure, or through a shared pointer. See "The bake stays per dimension". RFD 6, section "Baked
  tables", supersedes this rejection.

## What would reopen this

- A measurement of the bake on the vanilla data, for each dimension of a large server, that shows a
  delay that a player sees at a registry reload or at the start of a dimension. The measurement names
  its command and its numbers. RFD 6, section "Baked tables", supersedes
  this condition.
- A decision on U15 that gives a command a turn in the request order.
- A measurement of a large server in which the cost of one turn for each player action makes the
  tick too long.
- A behaviour that needs the placed state before the kernel applies the write.

These conditions were met, and the section "Each player action runs before the next packet" records
the result:

- A turn of each break in the request order (PLC-TCK-001, BRK-TCK-001), with no overlay.
- The test of `minecraft:can_place_on` at the turn (PLC-ORD-002).
