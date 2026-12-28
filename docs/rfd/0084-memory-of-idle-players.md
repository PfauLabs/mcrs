# RFD 84: The memory of an idle player and of an unused part

- Authors: andreypfau
- State: discussion
- Labels: engine, network, server, performance

This RFD states what an idle player and an unused part of the server can hold in memory. Read it
before you add a component to a player, a buffer to a connection or a part to the server.

## Terms

- **Idle player**: a player that stands still and sends only what the client sends by itself.
- **Idle connection**: a connection that has no packet to read and no packet to write.
- **Scratch**: a buffer that holds no data after its work ends.
- **Part**: a set of server code that one Cargo feature of `mcrs_minecraft_server` controls.
- **Table**: the Bevy storage for all entities that have the same set of table components.
- **Sparse storage**: the Bevy storage that holds a component outside the tables.

## Problem

A lobby holds thousands of players that stand still. Most of its memory is state of these players.
It also held code and data of parts that it never uses, such as world generation.

## Result

The measurement used a lobby hub with 2000 standing players and view distance 3. Both runs used
the same `release` build. This RFD does not record the command that produced these values.

| Value | Before | After |
|---|---|---|
| Resident memory | 215 MB | 157 MB |
| Live heap of the players | 107 MB | 64 MB |
| Time to the first 25 columns, p50 | 184 ms | 188 ms |
| Processor time | 27.5 s | 26.2 s |

The time to the first columns did not change. RFD 83 gives the meaning of the 25 columns.

## Decision

These are the choices of the branch that carries this RFD.

### 1. The skin of a player exists once

`ProfileProperties` of `mcrs_minecraft_profile` holds the properties of a profile. The bytes have
the wire form and the exact size, and they do not change. The server makes and checks them once,
at the login.

The connection, the session, the dimension and the tab list share these bytes. This is shared
ownership of one named type. The release rule is: each holder has one handle, and the last handle
that drops frees the bytes. Each holder belongs to one player and drops its handle when the player
goes. Determination 2 of RFD 71 gives this form for immutable values. This RFD applies it to a
value that connections and dimension worlds hold, not only `'static` pool tasks.
The maintainer decided this: a skin is an asset. An asset is immutable, so its holders can share it.

A profile enters a dimension, and moves between dimensions, as a value. It does not go through NBT.
The sender of the entity packets encodes the profile entry of an unlisted player only for a viewer.

### 2. An idle connection holds no scratch

- A record buffer lives as long as its batch.
- The reader and the writer have scratch only while they have work.
- The tasks of a connection share the traffic counters and the keep-alive state in one channel.
- A queue of an idle player keeps room for four packets.
- All connections share one encoded copy of the disconnect bodies.

The column queues of a view also go when they are empty.

The writer of a connection allocates the state of its frame hook when a batch arrives. It releases
that state when its queue is empty. The sessions of all connections share one copy
of the default registry facts. A session makes its own copy only when it changes a value.

### 3. Late and early state uses sparse storage

A component that a player gets after its spawn, or loses before its end, moves the player to
another table. A table does not give its capacity back. A full population can thus stay allocated
in two wide tables.

Such a component uses sparse storage. Examples are `PreGame`, `Latency`, `Replicated`, `Slots`,
`InSlot` and `MenuDrag`. Use this rule when you add a component that not every player has from
its spawn to its end.

A component that a server can remove before the player leaves also uses sparse storage. `GameProfile`
is an example. `PlayerFileState` holds only the values that the server reads or changes. The
other values that were in `PlayerFileState` are in `CarriedFileState`. A player has this component only when one of
these values differs from the default.

### 4. The body grid exists only while living bodies move

**Superseded**: the body grid is removed, so no tick builds or releases it. The push and the item
merge find their neighbours through the links between sections and entities
([RFD 58](0058-entity-physics-pass.md), "The push neighbours"). Objections 1 and 2 about the grid are
closed.

The motion pass reads the grid for the pushes between bodies. `NearbyEntities` of
`mcrs_minecraft_engine_entity_query` reads it for a placement, an attack and the search for the target
of a mob. It reads the grid only for the bodies that are not players: it tests each player at its own
position ([RFD 58](0058-entity-physics-pass.md)). So a tick builds the grid only when the dimension has a
living body that is not a player. A tick without one releases the grid and its buffers.

**Superseded**: an earlier version also built the grid for a request to place a block and for the
message `BodyGridRequest`, which the attack plugin wrote when PvP was on. No reader of players uses
the grid now, so the message is gone. A dimension with only players has no grid, also with PvP on.

### 5. An inventory stores only differences

- A client view has a common state, unknown or empty. It stores only the slots that differ.
- A slot policy has a common access. It stores only the slots that differ.
- A holder allocates its slots at its first stack.
- A holder with one menu holds it without a separate list.

### 6. A part that is off costs nothing

`mcrs_minecraft_server` has three default features for its parts.

| Feature | Part |
|---|---|
| `commands` | the command engine and the commands |
| `gameplay` | block support and drops, block placement, falling blocks, mob brains, player attacks, deaths and drowning |
| `worldgen` | the generators, the structures and the flat worlds; it includes `commands` |

`worldgen` includes `commands`, because the locate command reads the placement of structures.

- A server does not link, load or start a part that is off.
- A plugin that a server disables stays linked, because the plugin group names its type.
- Without `gameplay`, the engine uses inert block tables, and the server loads no loot tables.
- The registries that a client needs do not depend on the features.
- The command features of the chat crate and of the server state crate are off by default.
  Otherwise a dependency on one of these crates links the commands again.

CI checks the server library with all three features off.

### 7. A column version is held as one frame

The edge holds a column version as a `PackedPacket`, one frame of the newest protocol. The frame is
compressed when the server uses compression. It is plain when the server does not. The edge holds
only this copy. A client without compression thus gets the plain frame as it is.

The dimension sends the plain packet and does not know the compression threshold. The Muxer makes
the held frame in tasks of the background pool, outside the tick. Each task drops its buffers when
it ends.

A client of that protocol gets the held frame when its compression threshold permits the frame. For
the other forms, a background task unpacks the frame one time and makes each form. The task drops
its unpack buffers when it ends. A connection with no form unpacks the frame in the write phase of
the dispatch. Those buffers go at the end of the dispatch. RFD 60, "Compression on the background
pool", gives the rules.

The 64 MiB limit of the held versions counts the bytes that the edge holds. A column that waits for
its compression counts with its unpacked bytes. The limit of a column batch counts the unpacked
bytes.

The address and the length of the frame are still the key of the frame cache. The cache entry holds
the frame, so no other frame can have the same key while the entry exists.

### 8. A queue gives the room of a wave back

A container that holds its content releases the spare room when it uses less than a quarter of its
capacity. It keeps room for twice the use, and at least for 64 elements. An equal load in the next
tick thus does not allocate. `kept_capacity` of `mcrs_minecraft_numeric` is this rule.

A scratch buffer holds the load of one tick. One quiet tick between two loaded ticks must not release
all its room. When the use is below a quarter of the capacity, the buffer shrinks. It keeps the
largest of half the capacity, twice the use and 64 elements. `clear_scratch` of the same crate is
this rule.

A message buffer of Bevy keeps the size of its peak, because Bevy has no function that releases it.

### Result of decisions 7 and 8

This measurement also includes the writer state of section 2 and the two components of section 3. The
lobby hub had 75 players that stayed. Then 2000 players joined, left, and joined again. The hub used
the `release` build, `dirty_decay_ms:0`, and a release of its program pages each 10 seconds. Each
value is one run. Two runs of one build differ by about 2 MB
and by about 20 ms. The difference of the times is thus not a result. In this measurement, the
dimension still compressed the columns in its tick.

| Value | Before | After |
|---|---|---|
| Resident, first wave | 125.8 MB | 116.8 MB |
| Resident, the first wave left | 103.7 MB | 95.7 MB |
| Resident, second wave | 133.9 MB | 122.2 MB |
| Resident peak, from the kernel | 140.9 MB | 128.8 MB |
| Time to the first 25 columns, p50 | 243 ms | 224 ms |

### Smaller changes

The same branch removes second copies and spare capacity. Examples are the player name in the tab
list, the names of a registry index and the block state tables. The host moves the inputs of a
dimension and does not copy them into a second buffer.

## Mass leave

All players can leave in one tick, for example when a proxy restarts. The peak was then 17 MB above
the hold. The players did not cause it. The unload of the columns at the edge of the view starts
light epochs. Each epoch held two fields with one byte for each cell of its box, 27 MB for four
epochs at the same time.

An epoch now holds cells only for the sections that it writes. A field reads each other section from
the published light. All cells go when the epoch ends.

| Lobby hub, view distance 3 | 2000 before | 2000 after | 2300 after |
|---|---|---|---|
| Resident in the hold | 215 MB | 157 MB | 170 MB |
| Resident peak, from the kernel | 232 MB | 158 MB | 174 MB |
| Resident peak, sampled | 237 MB | 163 MB | 179 MB |

Each value is one run. Two runs of 2000 players without the light change gave the same hold within
1 MB.

A column from a save is still lit again when it loads. Nothing in the save records that a neighbour
changed after the light was stored. A specification must first say when stored light is valid.

## Options that were rejected

- **Encode the strings of a profile again for each packet.** The server keeps the strings and pays
  the encoding for each packet.
- **Keep only the encoded tab row.** A plugin then cannot read the skin.
- **Send the profile into a dimension through NBT.** A later step must then join equal copies.
- **Keep a slice of the login frame.** The slice holds the full frame in memory.
- **No held packet, with the version of the column as the key.** A client form without a frame must
  then ask the dimension for the packet and wait for it.
- **A periodic pass that shrinks all buffers.** The work is in proportion to the population, not to
  the change. A buffer also stays large until the next pass.
- **One feature for each plugin.** It gives many combinations that nothing checks.
- **New crates for the command halves of the chat and server state crates.** A feature gives the
  same result without a new crate.
- **A separate plugin group for a lobby.** It is a second list of the same plugins.

## What reopens this decision

- A measurement shows that the allocations of an idle connection, when work starts again, cost
  processor time that matters.
- A server needs one plugin of a part without the other plugins of that part.
- A plugin changes a sparse component of most players in each tick, and the access cost shows in
  the tick time.

## Objections

A second agent read sections 2, 3, 7 and 8 against the code. No second agent read the other sections.
Section 7 changed after that pass: the compression moved from the dimension to the background pool.

1. **The body grid is released and built again when its readers come and go.** This stands. Such
   ticks allocate.
2. **A lobby with `gameplay` and PvP on builds the grid in each tick.** This stands. The attack
   plugin asks for the grid also when no player attacks.
3. **CI checks only the server with all three features off.** This stands. It does not check one
   feature alone.
