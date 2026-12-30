# RFD 83: The first columns of a burst of joins

- Authors: andreypfau
- State: discussion
- Labels: engine, network, performance
- Superseded in part by: RFD 88 (section 5, and each statement that no order and no limit is shared
  between players)

This RFD states what the edge sends first when many players join at the same moment. It also states
what the edge does not do: no order and no limit is shared between players. Read it before you
change `BatchPacing`, `ColumnViews` or the frames that players share, or before you write a lobby
that delays the view of a player.

**Superseded in part.** RFD 88 gives all players one order and one window. The statement above, that no
order and no limit is shared between players, is no longer correct.

## Terms

- **Near column**: a column at a Chebyshev distance of 2 or less from the column of the player. A
  player has 25 near columns.
- **Batch**: the columns between `chunk_batch_start` and `chunk_batch_finished`.
- **Queue of full views**: code of a server that gives a new player a small view distance and
  restores the view distance in turn.
- **Introduction**: a run of packets that adds entities and says nothing about other entities.
- **Shared frame**: a packet or a run that is translated and compressed once for each client version.

## Problem

A lobby gets thousands of players in a few seconds, for example after a restart of the network. Each
player must first get the ground below and around it.

A lobby worked around this with a queue of full views (#1563), and `tools/lobby-server` held a copy.
The queue gives the view distance two meanings: what a player can see, and when the player gets it.
The client gets a false radius. Each server must write the queue and find its rate.

#1566 proposed a constant of the engine for this queue. The maintainer closed it, because it makes
the workaround official and does not remove the cause.

## What is known

All runs used the same hub, the same machine, view distance 3 and 3000 joins at the same moment. The
clients were 1.21.11 (55 %), 1.21.4 (33 %) and 26.1 (12 %). Each value is the median of the p50 of three
runs, in milliseconds.

| Run | 25 columns | Full view |
|---|---|---|
| queue of full views | 826 | about 14,400 |
| no queue | 1024 | 1160 |
| no queue, first batch of 25 columns | 884 | 1177 |
| no queue, no NPCs and no images | 617 | 767 |
| no queue, no NPCs and no images, first batch of 25 columns | 568 | 774 |

- The queue wins 200 ms for the near columns and costs 13 seconds for the view.
- The largest cost is not the far columns of other players. It is the scenery of the hub. The runs removed
  the NPCs and the images together, so they do not show the part of each.
- A profile of the burst gives about 39 % of the time to the translation in the connection writers,
  and about 31 % to the compression. The hub sends the same scenery to each player.
- A compressed column of this hub has about 2 KB.
- A second set of runs had 100 joins each second and view distance 10. These are single runs. On a link
  of 1 Gbit/s, the near columns came in 203 to 463 ms, with and without the queue. On a link of
  500 Mbit/s, each variant needed 7 to 10 seconds, because the link was full.

## Decision

The maintainer made these five choices. RFD 88 supersedes the fifth. The mechanism of section 3 is a
proposal of the agent, and the maintainer accepted it.

### 1. The first batch has 25 columns

`BatchPacing` starts with 25 columns instead of 9. The columns of a batch are sorted by distance, so the
first batch holds the 25 near columns when they are ready. A client that never answers gets one batch.

**Superseded in part.** With RFD 88, the near columns and the far columns of one tick are separate
batches. A client that never answers can thus get two batches in its first tick with columns. In a later
tick, a client can also have one unanswered batch more than its limit, for example 11 instead of 10.

### 2. The view distance means only the view distance

`MaxViewDistance` on a dimension or on a player limits what the player can see. The queue of full views
goes away from `tools/lobby-server`, with its setting and its option. A lobby needs no replacement.

### 3. The frames of an introduction are shared

A plugin sends the packets of its own entities as `OwnEntityState`. The bridge joins consecutive packets
to the same target into a run, when the run is an introduction. The plugin changes nothing.

These limits apply to a run:

- After an added entity, the run accepts its data, equipment, passengers, attributes, head rotation and
  motion. It also accepts the bundle delimiter. Another packet ends the run and goes out alone.
- The entity of such a packet is one of the last four that the run added. The check thus has a fixed cost.
- A run ends at about 64 KiB, and the next packets start a new one.

The bridge keeps the different runs and finds an equal run by a hash of its bytes. An equal run uses the
same buffer again, so the cache of RFD 60 finds its frames. Players who join in different ticks thus share
one frame. An introduction is a `Held` packet of RFD 60, so its frames stay while the bridge keeps the run.
A run that no player gets for 1200 flushes goes away. The kept runs have a limit of 4 MiB.
When they are larger at the end of a flush, the bridge keeps only the runs of that flush.

The rule for a packet of an entity needs the type of that entity, and each session keeps the types in its
own table. An introduction holds each type that it needs. One session thus translates it for all
sessions of the version, and the result is a shared frame.

Each session must still learn the types, because a later packet can be about these entities. The
translation writes one internal record for each added entity. The writer of each connection reads the
records and sends nothing for them. The session that translates does not keep the entities in its table.
It keeps only the type of the last four added entities.

Some hops keep more than the type, for example the data of a mannequin that an old client does not know.
Each hook row of a hop states what it reads. A route shares introductions when each packet that an
introduction can hold translates for the version. Other routes translate each introduction in each
session. Today the clients of 1.21.11 and newer share, and the
older ones do not. For those clients the packets of a run that need no type, such as the attributes, also
lose the shared frame that they had alone.

An introduction in the replication of the engine, such as a still body of RFD 67, shares its translation
in the same way. It does not share the compression, because its packets travel with the other changes of
one player.

### 4. No plugin interface is new

A plugin gets the shared frames without a new call. It sends the packets of its entities one after the
other and to the same target. Two sets of players are the same target when they have the same order.

**Superseded in part.** The shared frames still need no new call. RFD 88 adds the payload `Scenery`, which
names the column of an entity. A plugin uses it to get a place in the order.

### 5. No window is shared between players

**Superseded by RFD 88.** The far columns, the scenery and the map data of all players share one window.
The option that this section defers is now built. The old text stays for its reason.

An earlier draft gave the far columns of all players one window of bytes. The table above shows that the far
columns are not the cause, so the window has no measured gain. It is deferred, not rejected.

## Result

The second series ran on a Linux server with an EPYC 9454 processor. The hub had 4 cores and the
clients had 4 other cores. The joins, the clients and the view distance were the same as in the first
table. The hub had no queue in any run. The variants ran in turn, three times. Each value is the median
of three runs, in milliseconds.

| Run | 25 columns, p50 | 25 columns, p95 | Full view, p50 | Full view, p95 |
|---|---|---|---|---|
| first batch of 9 columns | 1512 | 1631 | 1579 | 1754 |
| first batch of 25 columns | 947 | 1398 | 1455 | 1685 |
| first batch of 25 columns, shared introductions | 880 | 1118 | 1270 | 1335 |

- The first batch gives most of the gain for the near columns.
- The shared introductions make the slow players faster: the p95 of the near columns falls by 280 ms. The
  full view comes 185 ms earlier.
- The processor time of the hub fell from 16.9 to 16.2 seconds. The peak of its memory did not change
  outside the noise: 350, 356 and 364 MB.
- The scenery still has a cost. Without the NPCs and the images, the same code gives 626 ms for the near
  columns and 858 ms for the full view.
- In a steady run, 2000 players joined at 100 each second. The near columns came in 188 ms instead of
  236 ms, and the full view in 338 ms instead of 386 ms. The processor time fell from 18.5 to 17.3
  seconds. These values are means of two runs.
- The two tables come from different machines. Compare values only inside one table.
- The server had other load in the third round. The order of the variants was the same in each round.

## Options that were rejected

- **A limit of 1 for a player (`MaxViewDistance::HELD`, #1566).** It makes the queue official.
- **A queue inside the engine.** It has the cost of the first row of the table.
- **A limit of joins for each tick, as Paper has.** The players wait outside the world. At 5 joins each
  tick, 3000 players need 30 seconds.
- **A public type for a scene that a plugin registers.** It is a new interface, and the existing plugins
  gain nothing.
- **Shared frames for the clients of 1.21.4.** The state of four hops must be copied into each session. The
  risk of a wrong state is high, and one third of the clients gains.

## What reopens this decision

- A real server fills its link while players join, and the near columns are late. Then the window has a
  cause. This condition is met in a measurement with a real lobby map and a limited link. RFD 88 gives the
  result and the new decision.
- Most of the clients of a real server use a version that does not share. Then the hops of that version need
  the work.

## Objections

A second agent read the code and this text. It ran nothing.

1. **The gain needs joins in the same tick.** Correct for the first version. The kept runs of section 3
   answer it.
2. **One third of the measured clients gains nothing from the shared frames.** This stands. The section
   "What reopens this decision" names the condition.
3. **The statement of a hook row is a promise that nothing checks.** This stands in part. A row that
   declares nothing counts as state of its own. A forgotten declaration thus costs sharing and not
   correctness. A false declaration can change the bytes. A test compares the shared and the separate
   translation of a mannequin and a zombie for each hop. It does not cover a new kind of state.
4. **The sharing is not visible to the author of a plugin.** This stands. One packet of another type splits
   the run, and only `framed_appends_total` shows it. The bytes stay correct.
5. **The runs do not show how much of the scenery is an introduction.** Correct. The section "Result"
   measures the change itself.
6. **A first batch of 25 columns is almost three times larger for a full link.** This stands. One
   hub with small columns was measured. The first condition of "What reopens this decision" covers it.
   RFD 88 now answers it for the far columns. The near columns still have no shared limit.
