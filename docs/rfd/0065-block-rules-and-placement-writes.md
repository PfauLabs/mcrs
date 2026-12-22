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

- A placement is its own kernel message. The kernel runs every step that reads a block at the turn
  of the request, and it reports the result.
- The placement plugin runs the steps that read no block when it handles the request.
- The kernel completes the cascade of each write before the next write.
- The overlay of pending writes serves the break systems only.
- The engine block simulation plugin owns the bake of the block rules.
- The bake stays per dimension.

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

### A placement is a kernel message

The kernel message `Set` carries one `WriteKind`, defined in `mcrs_minecraft_block_behaviour`. The
kinds are `Set`, `Adapt` and `Replace`. The kernel message `FollowUp` writes no block, so it is no `WriteKind`.
`BlockSetRequest` carries a `RequestKind`: a `WriteKind` or a `FollowUp`. The two share one Bevy
message, because their order in a tick decides the order of the updates. A placement is the kernel
message `Place`. It carries the clicked position, a `WriteId`, the cascade limit and an index into
`PhaseInput::places`. That slice holds one `PlaceWrite` for each placement of the phase: the
`PlaceRequest`, the UUID of the placer and the box of the placer at the handling. The large part of the
request stays out of `Message`, so the size of a message does not grow. The update flags keep only the
bits of the game.

`Adapt { listed }` is a set without `strict` (CON-RUN-001). `listed` is a `PropertySet` of
`mcrs_minecraft_block`: a bitset over the property indices of the block, so it names no wall side.
Each listed property keeps the value of the command. The kernel calculates each other calculated
property from the neighbours. That calculation does not read a listed calculated property, so wall
`up` comes from the calculated sides. It reads the listed properties that are not calculated, such as
`facing` of a gate. The placed state of a placement goes through the same calculation as an `Adapt` with an empty set,
followed by the support test (CON-RUN-006).

`Replace { expected }` writes only when the position holds the expected state at the turn of the write.
Else the result is the refusal `StateChanged`. A sender that reads the state at the handling uses it, so
the write does not put back a block that a cascade removed. The debug stick is the one sender. Its
message and its swing do not wait for the outcome.

`BlockBehaviour::place` and `BlockBehaviour::adapt_state` are two hooks. The vanilla implementation
calls one function of the connections for both, so a placement and an `Adapt` with an empty set give
the same connections. A block rule of another type must keep the two hooks consistent.

The command `/fill` without `strict` produces `Adapt`. It builds `listed` from the properties that
the command text names, through `BlockProperties::index_of`. A position that the mode `hollow`
empties is an `Adapt` with an empty set. The command then sends one `FollowUp`. The kernel
keeps the id and the position of each `Adapt` that changed a state. A `FollowUp` names a `WriteIdRange`,
the ids of the `Adapt` writes of the command, and an anchor position that routes the message. At the
`FollowUp`, the kernel makes the neighbour updates and the comparator updates of the positions with an
id in the range, in the order of the writes, and it removes them. The `FollowUp` has no id and no
outcome. An `Adapt` that no `FollowUp` names runs its neighbour updates and its
comparator updates at the end of the ingress of the step, so no `Adapt` loses them. A command with
`strict` sends `Set` with the flags of CMD-FILL-007 and no `FollowUp`.

An `Adapt` reads a neighbour in an unloaded section as air. The game loads the column first and reads
its blocks (CMD-FILL-008). The kernel cannot load a column, so a neighbour that the game would read as
a block can differ from air.

The command answers in a second system of the same tick, after the block simulation. It gives each
write an id of `WriteIds`, counts the outcomes `Written { changed: true }`, and sends the reply
(CMD-FILL-005, CMD-FILL-006). The result of the handler is 0, because the count is not known when the
handler returns.

After the write, the normal shape updates run. A neighbour that changes sends a shape update back,
and that update calculates the side to P again, also when the command listed that side. A `strict`
set calculates nothing and sends no shape update.

### One placement contract

`BlockBehaviour::place` takes the `PlaceRequest` and a read that returns a `Result`. It returns
`Placement { target, state }`, or a `WriteRefusal`. The request holds the clicked position, the face,
the cursor, the look, the sneak and the state that the held item places. The vanilla hook runs, in the
order of PLC-ORD-001:

- step 10: the target position, with the replaceable test at the clicked position and at the
  adjacent position;
- step 12: the state from the item and the click, with the connections of the target;
- step 13: the support test, which reads the target as the new state.

The kernel then runs step 14 and step 15 on the result. Step 14 tests the collision shape of the
state against the box of the placer from the request and against the other blockers. Step 15 is the
section access of the target: a target outside the dimension refuses the write with `OutsideWorld`.

- The hook reads every position that it needs, in a set that does not depend on the results
  (PLC-LOD-001). A read that fails refuses the placement with `Unloaded`.
- The placed state comes from tables that `BlockPlacing` of `mcrs_minecraft_block_support` bakes
  from the definitions: one row for each state and one row for each block. The tick reads no
  property by its name.
- The default hook refuses with `NotPlaceable`. A kernel with the inert rules has no replaceable test
  and no placed state, so it cannot place a block. The refusal gives the refresh, and the item goes
  back (PLC-TCK-007).
- A refused `Place` counts in `refused_placements`. A refused `Set` or `Adapt` counts in
  `refused_sets`.
- A tile task never sends a `Place`. The engine sends it in the inbound messages of the phase.

The reasons:

- The target, the connections and the support of a placed block depend on the world after the turns of
  the earlier requests and their cascades. Only the kernel sees that world.
- A placement system that calculates the target or the final state must run the cascades of the
  earlier writes itself. That is a second kernel.
- A bit for a concept of mcrs in a value that mirrors the game makes each reader mask it.

Sets and placements share one queue and one stamp order. The engine stamps the sets first, then the
placements, each kind in the order of arrival. The break systems write their sets before the
placement plugin runs, so a break of the tick reaches the kernel before each placement of the tick.
This order is not the request order of PLC-TCK-001: a break request that arrives after a placement
request still has its turn first. The inbound packets carry no sequence that the break systems and the
placement plugin share, and a break still reads the world at the handling. See "What would reopen
this".

### Placement checks and the write outcome

The steps of PLC-ORD-001 have two places (PLC-ORD-002):

- At the handling, `BlockPlacePlugin` of `mcrs_minecraft_vanilla_block_place` runs the steps that
  read no block: the reach, the cursor, the clicked height, an open teleport, the held item, the
  block item, the game mode and the operator blocks. In adventure mode it also runs the test of
  `minecraft:can_place_on` against the clicked block, through the overlay. The specification puts that
  test at the turn; see "What would reopen this".
- At the turn, the kernel runs steps 10 and 12 to 15 through `BlockBehaviour::place`.

The method `BodyView::occupants` returns the boxes of the blockers that overlap a box, except the
body with the UUID that the caller names. The kernel adds the box of the placer from the request
(PLC-TCK-004) and asks the view for the other blockers. A kernel without entities takes `NoBodies`.
The engine gives a view over the players that are not spectators and the living entities of
`BodyGrid`.

A writer that needs the result of a write puts a `WriteId` in its request. The kernel then adds
one `WriteOutcome { id, pos, result }` to `StepOutput::outcomes`, with the target position. The result
is `Written { state, changed }` or `Refused(reason)`.
`state` is the state that the world holds after the write, so it differs from the written state when a
callback replaced it. The reasons are `Unloaded`, `OutsideWorld`, `NotWritable` (the section is
readable but this shard does not write it), `NotPlaceable`, `Unsupported`, `Obstructed` and
`StateChanged` (the write is a `Replace`, and the position holds another state). The engine sends each outcome as the message
`BlockWriteOutcome` of `mcrs_minecraft_engine_block_update`. Each sender takes its ids from the
resource `WriteIds` of that crate, so an id is unique across the senders of a tick.

The plugin has one observer and one system in one tick:

1. The observer of `UseItemOnRequest`: the handling, when the packet arrives. A request that passes takes one item
   from the held stack outside creative mode, and it sends a `BlockPlaceRequest` with an id of
   `WriteIds`. A later packet of the tick reads the stack without that item (PLC-TCK-007), and a
   later change of the selected slot does not change the item of the request.
2. `TickSet::WorldWrite`, after `BlockSimulationSet`: the answer. For `Written { changed: true }`, it
   writes the swing. For `Written { changed: false }`, a refusal, or when no outcome arrives, it gives the item back: to the stack of the hand slot,
   or to an empty hand slot, else by the insert rule, else as an item entity at the placer. It also
   sends the message of PLC-HGT-004 when its conditions are true. In each case it then sends the
   refresh, with the states of the world after the turn and its cascades (PLC-TCK-005).

The answer of the fill command runs before the answer of the placement (`WriteAnswerSet::Fill`, then
`WriteAnswerSet::Placement`), and `BlockSimulationPlugin` configures that order once. A request with no outcome is answered as a refusal. This is true when a dimension has no block rules,
so the kernel does not run. The engine sends the acknowledgement of each request.

The reasons:

- Each step that reads a block gives the result of the game only after the turns of the earlier
  requests. Only the kernel sees that world.
- The steps at the handling read only the request and the placer. They can run before the turn, and a
  refusal there sends no request.
- The item leaves the stack at the handling, so two requests of one tick cannot use one item.
- An outcome keyed by an id of `WriteIds` lets another writer, such as a command, read its results
  with no new message.

### The engine checks a use before a plugin sees it

`BlockBreakPlugin` of `mcrs_minecraft_engine_block` handles the packet of a use on a block when it
arrives, in these steps:

1. The check. It gives the request one `UseItemOnState`: `Open` or `Refused(reason)`.
2. For an `Open` request, the event `UseItemOnCheck`. An observer can claim the request.
3. The event `UseItemOnRequest` with the final state: `Open`, `Refused` or `Claimed`. The uses of an item
   are observers of this event. The message `UseItemOnRequest` is only the record from which the engine
   makes the acknowledgement.

The reasons of a refusal are these:

- `Invalid`: the sequence is negative, the block is out of reach, or the cursor is out of range. The
  player gets no block state.
- `Height`: the clicked position is outside the height limits (PLC-HGT-001).
- `Teleport`: a teleport is open (PLC-TEL-001).

The engine sends no answer for a refusal, because the message and the refresh are vanilla behaviour.
The placement sends them.

The reasons:

- The steps 2 to 6 of PLC-ORD-001 come before the use of the clicked block. A plugin that runs
  before them acts on a click from any distance.
- One check at the entry replaces one check in each plugin.
- The spectator mode is not a refusal. A spectator can open a block with a screen (PLC-INT-005).
- Bevy gives no order to the observers of one event. Two events put each claim before each use of an
  item. `RequestCheck` and `RequestResult` of the inventory have the same shape.
- A set of systems in the tick is not an option. A packet takes effect in its observer, so that a later
  packet of the tick sees its result.

### A plugin claims a use in its check

An observer of `UseItemOnCheck` reads the request and calls `claim`. For a claimed request, the placement
takes no item, sends no `BlockPlaceRequest` and sends no height message. The refresh and the
acknowledgement do not change, so the client drops its prediction.

The debug stick is a use of an item (`debug-stick.md`, DBG-USE-003). It is an observer of
`UseItemOnRequest`, as the placement is, and it claims nothing. A claim of a plugin thus always stops the
stick. The two observers need no order, because one stack is not a block item and a debug stick.

The reasons:

- The claim is a property of one request, so the request holds it, and no system clears it.
  `MenuOpenCheck` holds its refusal in the same way.
- `claim` returns `true` only to the first caller. Two plugins that read one request cannot both act on it.
- The state and the request of the check are private. A plugin cannot change a checked request.

A claim of the main hand covers the off hand of the same click. The client does not know that a plugin
handled the click, so it can send an off-hand request (PLC-HND-003). Without the rule, a block in the
off hand is placed. The engine claims an off-hand request when the last main-hand request of the player
was claimed, and it sends no `UseItemOnCheck` for it. One component on the player holds this fact.

- The rule uses the last main-hand request, not a difference of the sequences. The difference is 1 or 2
  (PLC-HND-006).

### The cascade of each write completes before the next write

The kernel applies one message with its shape updates and its neighbour updates. Then it applies the
next message. This is the semantics of one set outside a chain in the game (`block-simulation.md`,
SIM-NBR-003). The result of a write then does not depend on the writes after it in the same tick.

### The overlay of pending writes serves the breaks and the debug stick

`PendingWrites` in `mcrs_minecraft_engine_block` holds the direct writes of the break systems and
of the debug stick in the tick. `BlockWrites` writes and reads it, and `PendingBlocks` reads it. A
placement records nothing in it. Its test of `minecraft:can_place_on` reads the clicked block through it. The
stored block entity counts for that test while the overlay holds the same kind of block as the world. These are the
properties of the overlay:

- It holds only the direct writes, never a cascade.
- It holds only loaded positions. A write never makes an unloaded position readable (PLC-LOD-001).
- A command such as `/fill` does not record its writes. The order of a command and a placement in one
  tick is open (`block-placing.md`, U15).
- `BlockBreakPlugin` owns it and clears it after the block simulation of the tick.

The overlay stays because a break still reads the world at the handling: the state that it hits,
the other part of a door or a bed, the dig rate and the old state of the level event. The drops and
`BlockBroken` come from these reads. A break becomes a kernel message only with a break hook and with
drops and events that come from its outcome.

The debug stick reads the clicked state at the handling for the same reason: its message to the player
names the new value (`debug-stick.md`, DBG-MSG-001). Two clicks of one tick must give two steps, so
the second click reads the write of the first one.

### The engine owns the bake

`BlockSimulationPlugin` holds two `fn` pointers and inserts them as the `BlockBake` resource: one
bakes the rules and one bakes the drops. The
plugin bakes the rules and the drops. It bakes the rules again when the blocks or the registries
change. It bakes the drops again when these change or when the item table changes, and then it derives the tick tables, for example the random tick index, again. The
vanilla layer names its rule type once.

The bake, the rebuild and the derived tables are one materialization, so they get one owner. A stored
callback is a `fn` pointer, as the rules of `CLAUDE.md` ask.

### The bake stays per dimension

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

## Rejected options

- A placement bit in the update flags. The flags mirror the game; see "A placement is a write kind".
- The placement system calculates the final state and sends a plain set. The state misses the cascades
  of the earlier writes (PLC-TCK-002).
- The overlay holds the cascades too. The overlay then runs the kernel a second time, outside the
  kernel.
- The plugin selects the target and the kernel compares it with the target at the write. A request
  after an earlier request of the tick then refuses where the game places the block at the next
  position (PLC-TCK-001).
- A second queue for placements that the kernel applies after all sets. It needs its own order rule.
- The kernel applies all writes first and all cascades after them. The game completes each request
  with its cascades. Two writes with a common neighbour then give a different end state.
- One bake in the main app that the dimensions share: through a generic `DimInput`, through type
  erasure, or through a shared pointer. See "The bake stays per dimension".

## What would reopen this

- A measurement of the bake on the vanilla data, for each dimension of a large server, that shows a
  delay that a player sees at a registry reload or at the start of a dimension. The measurement names
  its command and its numbers.
- A decision on U15 that commands record their writes in the overlay.
- A behaviour that needs the placed state before the kernel applies the write.
- A shared arrival sequence for break requests and placement requests, with a break hook in the
  kernel. Then a break has its turn in the request order (PLC-TCK-001, BRK-TCK-001), and the overlay
  goes.
- A form of `minecraft:can_place_on` that the kernel can test at the turn (PLC-ORD-002).
