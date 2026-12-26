# RFD 88: What a joining player gets first

- Authors: andreypfau
- State: discussion
- Labels: engine, network, performance
- Supersedes in part: RFD 83 (section 5, and each statement that no order and no limit is shared
  between players)

This RFD states the order in which the edge sends columns, scenery and map data to all players. It
also states the limit for the bytes in flight. Read it before you change `ColumnViews`, `LinkWindow`
or `HeldScenery`, or before you write a plugin that shows its own entities to a player.

## Terms

- **Near column**: a column at a Chebyshev distance of 2 or less from the column of the player. A
  player has 25 near columns.
- **Far column**: each other column of the view.
- **Full view**: all columns of the view. A view distance of 3 gives 81 columns.
- **Scenery**: a packet that a plugin sends for a named column, such as the packet that adds an NPC
  or an item frame.
- **Map data**: the packet with the picture of a map.
- **Join**: the time from the entry of a player into a dimension to the end of section 1. A login, a
  respawn and a change of dimension each start a join.
- **Answer**: the reply of a client that shows that it read a batch of columns or a group of scenery.
- **In flight**: sent, not answered, and sent less than 20 ticks ago.
- **Window**: the limit for the bytes in flight of all players together.
- **Floor**: the smallest size of the window.

## Problem

A lobby gets thousands of players in a few seconds. Each player must first get the ground below and
around it.

RFD 83 gave each player its near columns first. It gave no order between players. The edge gave the
far columns, the entities and the map pictures of early players to the sockets at once. A full link
then sent these bytes before the near columns of later players. RFD 83 named this case as a reason to
open its decision again.

A wall of map pictures makes this worse. The wall of the measured lobby has 44 maps.

## Decision

The maintainer made these choices:

- the order of section 1;
- the size of the window is not a constant for one link;
- the rule uses no numbers of TCP from the kernel, because a simple rule in safe code is enough.

The rule of section 2, its constants and the interface of section 3 come from the measurements and from
the code.

### 1. The order

In each tick, the edge serves all players in this order:

1. the near columns;
2. the scenery of the near columns, item frames included;
3. the map data of the near columns, and map data without a column;
4. the far columns of each player that waited 5 seconds for the window;
5. the other far columns;
6. the scenery of the far columns, and of columns that are not in the view;
7. the map data of these columns.

The first version of this RFD had all map data in the last step. A player then saw empty frames on the
walls around it until the full view was there. The maintainer thus moved the map data of the near columns
before the far columns.

Each step serves all players before the next step starts. A player can be in a later step than another
player, because each client and each column has its own pace.

These rules apply to the columns, also after the join:

- The near columns and the columns of step 4 have no shared limit. Only the pacing of the player and the
  limit of one batch, 16 MiB, apply.
- The other steps share the window. The scenery of the near columns is also one of them.
- The order uses the current position of the player. It thus applies also to a player that moves.
- One tick can give a player two batches, one with near columns and one with far columns. A client that
  answers slowly can thus have one batch more than its limit, for example 11 instead of 10. This can
  occur in any tick, not only at the start.

The order of scenery and map data applies only during a join:

- The bridge holds scenery and its map data until the column is sent. It holds map data without a column
  until all near columns are sent.
- A join ends when the player got all columns of its view once, and the window has room
  for all that the bridge still holds. It ends after 100 ticks, which is 5 seconds, in any case.
- At the end, the bridge sends all that it still holds, in the order in which it came.
- After the join, scenery and map data go at once, as before this RFD. The bridge then holds nothing,
  reports nothing and sends no ping. A walk of the player starts no new join.

A respawn packet releases all that the bridge holds for the player. These packets go before the respawn
packet and outside the order. The respawn then starts a new join.

The bridge adds the released packets after the other packets of the same tick. The far columns of a
player can thus go before the scenery of its near columns when one tick releases both. The order between
two players for the room in the window does not change.

### 2. The window

The window is 9/8 of the highest recent answer rate, and at least the floor. The edge calculates it in
each tick:

1. It adds the bytes that the clients answered in the last 5 ticks. This is 250 ms at 20 ticks each
   second.
2. It reduces the kept peak by 1/32. The peak thus falls to one half in about 22 ticks.
3. It keeps the larger of the two values as the new peak.
4. The window is the peak plus 1/8 of the peak, or 128 MiB when that is larger.

All values are bytes before compression. The extra 1/8 lets the window grow when the link can carry
more.

The near columns are not limited, but they count as bytes in flight. They thus reduce the room for the
other steps. The edge tests the room before each column and before each group of scenery. A group is all
scenery of one player for one column, or all that the end of a join releases. The edge releases a whole
group, because a part of it can hold an open bundle. One player can thus pass the limit by one column or
by one group.

The answer to columns is the batch answer that each client sends. The answer to scenery and map data is
a `pong`. The edge sends at most one `ping` for each player and tick, after the last group of that tick.
Its answer is for all groups up to that tick. The id of the `ping` holds the tick, so a late answer from
an earlier dimension never confirms a later group. The edge sends these pings only during a join. RFD 73 says that the server sends no play ping until a check reads the answers. This ping has a
different reader, the window. It amends determination 1 of RFD 73 for the time of a join.

An entry without an answer leaves the count after 20 ticks. Its bytes do not count as answered. A client
that never answers thus cannot hold the window. When a player leaves a dimension or the server, its entries
leave the count and do not count as answered.

A far column has a wait limit of 100 ticks. After this time, the far columns of the player go in step 4.
Only a tick in which the window had no room for a ready far column of the player counts. A tick in which
the player waits for its own answers does not count. The count starts again when the player gets a batch
of far columns, so step 4 gives such a player one batch in 5 seconds.

Under load, the edge can merge several waiting ticks into one step. All times of this section and the end
of a join then count each merged tick. The answered bytes are divided evenly between the merged ticks.

One player can have at most 16 MiB of held packets. When a packet passes this limit, the bridge releases
all that it holds for the player and holds nothing more in this join. The bytes then count in the present
limit for the unsent bytes of a connection, 256 MiB. A connection above that limit is closed.

### 3. The interface for a plugin

A plugin sends the packets of its own entities as `PacketPayload::Scenery` with a target, the column of
the entity and the encoded packet. During a join, the bridge holds the packet until the edge releases it.
The packets of one player and one column keep their order. The example `hologram` shows such a plugin.

The bridge recognises map data by the packet id. It holds map data in both forms, `Scenery` and
`OwnEntityState`. An `OwnEntityState` has no column, so its map data goes after the near columns, in step 3.
A plugin that has maps far away sends them as `Scenery` with the column of the frame.

A plugin sends the later packets about such an entity as scenery of the same column. The packet that
removes entities is also safe in an `OwnEntityState`. When the bridge holds scenery of a column, it puts
this packet behind all that it holds. The later scenery, map data and `OwnEntityState` of the player then
go behind the removal until the end of the join. The removal thus never overtakes the entity.

Any other packet in an `OwnEntityState` goes at once, as before. The shared frames of RFD 83 work for
both forms. A run of scenery has one target and one place in the order.

The edge and the bridge talk through `SceneryReport` and `SceneryRelease`. These are not payloads, and a
plugin does not write them.

## Open weaknesses

- **The entities that the engine replicates are not in this order.** They go as before. A lobby that
  shows many of them does not get the full gain.
- **A slow link can pass the limit.** An answer can need more than 20 ticks. The edge then stops the
  count of bytes that still wait in the queue of the link.
- **The end of a join after 5 seconds has no order.** A player whose view is not complete then gets its
  scenery and its map data together, outside the window. A client that never answers is such a player.

## Result

The next table compares the two orders of the map data. Each value is the mean of the medians of two
runs, in seconds. "Late maps" is the first version, with all map data in the last step. "Near maps" is
the order of section 1.

| Case | Order | 25 columns | 44 maps | Full view |
|---|---|---|---|---|
| 200 players evenly, 900 Mbit/s | late maps | 0.20 | 0.35 | 0.35 |
| | near maps | 0.20 | 0.25 | 0.35 |
| 2300 players, 900 Mbit/s | late maps | 0.86 | 5.38 | 2.69 |
| | near maps | 0.80 | 1.40 | 5.19 |
| 800 players, 300 Mbit/s | late maps | 1.27 | 5.87 | 3.53 |
| | near maps | 1.51 | 2.42 | 5.34 |

The maps of this lobby need about as many bytes as the far columns. In a wave on a full link, the maps
thus come 3.5 to 4 seconds earlier, and the full view comes about 2 seconds later. With 2300 players, the
full view is then later than before this RFD, 5.19 seconds instead of 4.28. When the link is not full,
only the maps change.

All other values of this section are from the first version, with late maps.

The runs used a real lobby map, view distance 3 and a `release` build. A join needs about 385 KB. The
players joined in groups of 150 in 5 seconds, unless a row says otherwise. The clients were test clients,
and the link was a limited loopback link.

Each value is in seconds, as median / 95th percentile. Each case has one to three runs, and
the value is their mean. A small difference thus has no meaning. "Before" is `main`.

The first table uses the rule and the constants of this RFD. The first and the
last row are runs of the final code. All other runs came before three corrections: the count of the wait
for the window, the entries of a player who leaves, and the merged ticks.

| Case | 25 columns, before | 25 columns, after | Full view, before | Full view, after |
|---|---|---|---|---|
| 900 Mbit/s, 2300 players | 1.47 / 2.43 | 0.86 / 1.01 | 4.28 / 5.08 | 2.62 / 3.02 |
| 900 Mbit/s, 60 ms more round trip, 2300 players | 2.18 / 3.74 | 1.30 / 1.54 | 3.71 / 5.06 | 3.03 / 3.49 |
| 300 Mbit/s, 800 players | 2.29 / 3.01 | 1.37 / 2.05 | 5.19 / 6.22 | 3.38 / 4.40 |

In the next cases, 200 players joined evenly in 5 seconds at 900 Mbit/s. The link was not full. The time
to the near columns is equal within 2 %.

| More round trip | Full view, before | Full view, after |
|---|---|---|
| none | 0.34 / 0.36 | 0.34 / 0.36 |
| 60 ms (first version) | 0.73 / 0.78 | 0.74 / 0.79 |
| 150 ms | 1.49 / 1.65 | 1.46 / 1.66 |
| 300 ms (first version) | 2.85 / 3.16 | 2.75 / 3.15 |

The first version of the code also held scenery and map data after the join. The two rows with this mark
were not repeated.

The next cases used the first version with a floor of 16 MiB. They were not repeated. A cell
with one value gives only the median.

| Case | 25 columns, before | 25 columns, after | Full view, before | Full view, after |
|---|---|---|---|---|
| 900 Mbit/s, 0, 60 and 150 ms more round trip mixed, 2300 players | 1.88 / 3.69 | 1.05 / 2.15 | 3.59 / 5.07 | 2.59 / 3.22 |
| 5000 Mbit/s, 2300 players | 0.27 | 0.27 | 0.40 | 0.41 |
| 900 Mbit/s, 1000 players | 0.36 | 0.36 | 0.64 | 0.60 |

- On a full link, the near columns and the full view come earlier, also for the slow players.
- On a link that is not full, the times do not change outside the noise.
- In two runs one after the other, with 2300 players and 60 ms more round trip, the server used the same
  processor time before and after.

### What gets worse

- **A large wall of maps delays the far columns of a wave.** The first table of this section shows it.
- **The last players of a wave wait longest for the far columns.** They get their near columns early, but
  the far columns wait for room in the window.

### What is not measured

- the entities that the engine replicates;
- a lobby behind a proxy, when the narrow link is behind the proxy;
- the end of a join after 5 seconds, and the limit of 16 MiB for held packets;
- real players.

## Options that were rejected

- **A fixed window.** A window of 256 MiB gave the near columns in 0.56 s and the full view in 2.61 s at
  900 Mbit/s. This is better than the rule of section 2 for the near columns. With 60 ms more round trip,
  the full view needed 5.1 to 9.1 s, and `main` needed 3.7 s. One constant fits one link.
- **An estimate of the base round trip from the answer times.** It could not tell a queue from the slow
  start of TCP. In some runs up to 1760 of 2300 players stayed without the full view. In other runs the
  window grew past 1 GB.
- **The numbers of TCP from the kernel.** The maintainer rejected them. A simple rule in safe code is
  enough.
- **A floor of 16 MiB.** With 150 ms and with 300 ms more round trip, none of 200 players got the full
  view on an idle link.
- **Another length of the answer time.** The table shows the medians at 900 Mbit/s. A length of 3 ticks
  needs 3.98 s for the full view with 60 ms more round trip. These runs used a floor of
  16 MiB.

  | Ticks | 3 | 4 | 7 | 9 |
  |---|---|---|---|---|
  | 25 columns, seconds | 0.61 | 0.72 | 1.06 | 1.18 |

- **A queue of players.** RFD 83 rejects it. A queue gives the view distance a second meaning and delays
  the full view by seconds.

## What reopens this decision

- A lobby behind a proxy shows late near columns, because the narrow link is behind the proxy.
- A lobby shows that the replicated entities delay the near columns. They then need a place in the order.
- A real server shows that the late far columns disturb its players more than late map pictures.
- A link of a real server is idle, and players still wait for the window. The floor is then too small.
- A link of a real server is much slower than 300 Mbit/s. The floor is then possibly too large.

## Objections

A second agent reviewed the first version of the code and of this text. Objections 4 to 9 come from it.

1. **The floor is also a constant.** This stands. The window grows above the floor by a measurement. Below
   the floor, one number applies to each link.
2. **The bytes are counted before compression.** This stands. The link carries compressed bytes. The
   answers are counted in the same unit, but the floor has no fixed size on the link.
3. **Most cases have one run.** This stands. The large differences are clear. The small ones are not.
4. **Scenery of a column that never comes stays in memory without a limit.** This was correct. A hold now
   ends after 5 seconds and has a limit of 16 MiB for each player.
5. **An animated map brings back the pings that RFD 73 removed.** This was correct. For 2000 players that
   stand still, the first version sent 40,000 pings each second. Now no ping goes after the join.
6. **Each map frame arrives one tick late, also on an idle link.** This was correct. After the join,
   scenery and map data go at once.
7. **Late far columns go before the near columns of new players.** This was correct. They now have their
   own step after the near columns and their scenery.
8. **A release of a part can leave a bundle open on the client.** This was correct. The edge now releases
   only whole groups.
9. **The author of a plugin must know the rule for a removal.** This was correct. A removal in the old
   form is now safe. A removal as scenery of another column can still overtake the entity.
