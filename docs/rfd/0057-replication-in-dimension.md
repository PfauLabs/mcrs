# RFD 57: Entity replication inside the dimension world

- Authors: andreypfau
- State: discussion
- Labels: engine, network, replication

This RFD moves entity replication from the host into the dimension world. Replication is the
work that tells each client which entities it sees and how they change. Read this RFD before you
change how an entity reaches a client, how a client sees other players, or what crosses
`DimOutput`.

The maintainer made the determinations in section "Maintainer determination". The author filled
in the details. The text marks each detail as a proposal of the author. The section "Open
questions" holds the points that the maintainer did not settle.

## Terms

- **Host**: the main app. It owns the connections, the sessions and the server-wide data.
- **Dimension world**: the sub-app that ticks one dimension. One dimension is one world.
- **Subject**: an entity that a client can see: a player, a mob, an item, a falling block.
- **Viewer**: a player whose client receives the packets of a subject.
- **Pair**: a viewer and a subject that the viewer sees.
- **Last-sent state**: the values of a subject that a viewer received last. A delta move, a
  change of entity data and an attribute update compare with it.
- **Held columns**: the columns that a client holds, because the server sent them and the client
  did not forget them.

## Problem

1. **The host keeps a second world model.** The dimension world holds the truth of each entity.
   The host keeps a copy of positions, tiles, viewers and ranges in `Muxer` of
   `mcrs_engine_muxer`. The dimension world feeds that copy through an intermediate form: tile
   events, tile deltas and replication reports. The copy exists only to choose recipients
   outside the tick.
2. **Five lists of viewers.** The host holds a viewer in `Session` and `SessionPlacement`, in
   `EntityReplication`, in `Muxer.viewers`, in `EntityCodec.owners` with `HoldSet`, and in the
   entries of `PlayerList`. Five writers keep five copies of one fact.
3. **Seven copies of a player position.** `Transform` is the truth. `Replicated.tile`,
   `TileEvents` with `TileDeltas`, `EntityReplication`, `Muxer.homes` with `Muxer.tiles`,
   `EntityCodec.subjects` and one `DeltaBase` per tier hold copies. Only the last-sent value is a
   requirement of the protocol.
4. **Defaults that differ from the game, without a maintainer choice.** The build pairs players
   by a square of 4 tiles, caps the visible players at 200, sends far players at lower rates by
   tier, spends a byte budget per viewer, lists the 80 nearest players per dimension, sends the
   latency each 1200 ticks and drops mob moves for a slow connection. RFD 2 asks for a deliberate
   difference to come with options and a maintainer choice. No such choice is recorded. The
   numbers are estimates from a model of packet sizes, not measurements.
5. **Cells make the model necessary.** The host model merges the viewers of several cells of one
   dimension. The cut of cells removes that reason. After the cut, the host model only repeats
   what the dimension world knows.

## What is known

Each statement below is a read of the code at `origin/main`, commit `8de506f690`, unless the
row says something else.

| Fact | Value | Command |
|---|---|---|
| `mcrs_engine_muxer` | 2462 lines. `chunk_stream.rs` (147 lines) is a column stream, not entity replication | `wc -l crates/engine/core/mcrs_engine_muxer/src/*.rs` |
| `mcrs_engine_tile_delta` | 208 lines: tile delta, tier, tile blob, the trait `ReplicationCodec` | `wc -l` |
| `mcrs_minecraft_replication` | 316 lines: the reports `ReplicationData`, `PlayerData`, `MobReport` and small wire helpers | `wc -l` |
| `mcrs_minecraft_replication_codec` | 4810 lines, no Bevy. `entity_codec.rs` 1407, `mob_tracker.rs` 989, `mob_trackers.rs` 679, `player_list.rs` 530, `delta_base.rs` 326 | `wc -l`; `[dependencies]` of its `Cargo.toml` |
| Host edge, entity part | `entity_replication.rs` 182, `muxer_stage.rs` 390, `muxer_link.rs` 239, `muxer_plugin.rs` 56, `backlog.rs` 51 | `wc -l crates/engine/host/mcrs_minecraft_engine_edge/src/*.rs` |
| Host edge, column part | `column_views.rs` 898 holds the held columns of each session | same |
| Dimension world, entity part | `tile_events.rs` 67, `replicated.rs` 17, `mob_news.rs` 111, `departures.rs` 54, `published_tile.rs` 12, `hold_unseen.rs` 23 | `wc -l` |
| Pairing of players | `VIEW_RADIUS = TileRadius::new(4, 0, 4)` | `grep -n VIEW_RADIUS crates/engine/host/mcrs_minecraft_engine_edge/src/entity_replication.rs` |
| Tiers, cap, budget | `REACH = [32, 64, 128]`, `CAP = 200`, `BUDGET = 32 * 1024 / 20`, intervals `[2, 4, 10, 20]` | `grep -n const crates/engine/core/mcrs_engine_muxer/src/planner.rs crates/engine/core/mcrs_engine_tile_delta/src/tier.rs` |
| Player list | `LISTED_CAP = 80`, `ENTRY_LINGER_TICKS = 600`, `LATENCY_INTERVAL_TICKS = 1200` | `grep -n const .../replication_codec/src/player_list.rs` |
| Throttle | `BEHIND_BYTES = 512 KiB`, `CLEAR_BYTES = 64 KiB` | `grep -n const .../edge/src/backlog.rs` |
| `DimOutput` already carries packets | `ClientOutput.packets: Vec<OutboundPlayerPacket>`; a target can be `PacketTarget::PlayerSet` | `crates/engine/host/mcrs_minecraft_engine_channel/src/to_muxer.rs`, `crates/engine/core/mcrs_minecraft_engine_bus/src/outbound.rs` |
| Frame once | `SharedFrames` of `mcrs_minecraft_network` frames a shared payload once per compression threshold, in `dispatch_encode` | `grep -rn SharedFrames crates` |
| Ids | Players take odd ids from the session. Other entities take even ids from a range that the host grants. `MotionHold` freezes an entity until it has an id | `crates/engine/player/mcrs_minecraft_engine_player_state/src/network_id.rs`, `crates/engine/world/mcrs_minecraft_engine_dimension/src/entity_ids.rs` |

Facts about the game enter this RFD as rules of `docs/spec/entity-tracking.md`. A model wrote
that specification, so it is a description of the game and not a proof. Before a step changes
behaviour, an agent that did not write the rule checks each rule that the step names against
the game, with the tools of `docs/spec/README.md`. The rules that this RFD uses:

- TRK-RNG-001: the tracking range is the smaller of the range of the type and 16 times the view
  distance of the viewer.
- TRK-RNG-002: a pair exists when the horizontal distance is in range, the subject is not the own
  player, and the client holds the column of the subject.
- TRK-RNG-003: the server can check the conditions at times other than those of the game.
- TRK-RNG-004: the spawn bundle goes out only after the column reached the viewer.
- TRK-UPD-001 to TRK-UPD-017: the updates of a subject from its last-sent state.
- TRK-SPN-001, TRK-SPN-002: the spawn bundle.

These statements about the game are not rules yet and are not checked: all players of the
server are in the tab list; a client drops a player subject whose profile entry did not arrive
first; the period of the latency update; the update interval of a player
subject; join and leave messages go to all players. The step that depends on each one gets a rule
first.

## Proposal

### Replication is a projection phase of the dimension tick

The tick of a dimension world ends with a projection phase. In that phase, one system pairs and
one system encodes. The bytes leave through `DimOutput`. The host does not hold a copy of an
entity.

AGENTS.md names this phase: "project derived state; encode packets in parallel per connection".
The old rule "the tick never reads the Muxer" goes with the Muxer.

### State on entities

Each value has one class and one owner. The classes come from the skill `bevy-ecs`.

| Component | On | Class | Owner | Proposal of the author |
|---|---|---|---|---|
| `Viewers` | a subject | materialized derived state of positions, view distances and held columns | the pairing system | a sorted small vector of viewer entities with their sessions |
| last-sent state | a subject | authoritative: what the clients of its viewers hold | the encode system | one value for each subject, shared by all its viewers, as the game does |
| `HeldColumns` | a player | authoritative: what the client holds | the system that sends columns | a set of column positions |
| view distance | a player | authoritative | the serverbound client settings | `PlayerViewDistance`, which exists |

The game keeps one last-sent state for each subject, not one for each pair. A new viewer gets
the spawn bundle from the current state, so it needs no base of its own. The author proposes this
model. The tiers need one base per tier today; without tiers, one base is enough.

### One pairing system

The pairing system applies TRK-RNG-001 and TRK-RNG-002 to every subject. Players, mobs and items
use one rule. The range comes from the type table of the specification.

Work follows change, as AGENTS.md asks. TRK-RNG-003 lets the server check at other times. The
author proposes that the system checks a pair when one of these changes:

- the subject moves to another section;
- the viewer moves to another section, or changes its view distance;
- the held columns of the viewer change;
- a subject spawns or despawns, or a viewer joins or leaves the world.

The system finds the candidates in an index of subjects by column. The index has one owner and
changes only when a subject changes column. The author proposes that the index is a resource of
the dimension world. Open question 2 asks whether it reuses `BodyGrid`.

The pairing system writes `Viewers`. For each new pair, it queues a spawn bundle. For each lost
pair, it queues a removal for the viewer.

### One encode system

The encode system runs over the subjects that changed and have at least one viewer. It runs in
parallel. For each subject, it calls the packet functions of `mcrs_minecraft_replication_codec`
with borrowed components and the last-sent state. The functions take `&` data and a caller's
buffer. They hold no copy of ECS data.

- **Encode once.** The update of a subject is encoded once and goes to all its viewers. The
  spawn bundle of a subject is encoded once in a tick and goes to all its new viewers.
- **Removals.** Each viewer gets one removal packet for the subjects it lost in the tick.
- **Temporal facts.** Swings, hurt, death, pickup and entity events are messages in the
  dimension world. The encode system reads them and sends each to the viewers of its subject. A
  swing also goes to the own player where the specification says so.
- **Own client.** The state of the own player for its own client keeps its separate path: pose
  entries, own attributes, health. It writes `OutboundPlayerPacket` once, not also an
  intermediate form.
- **No allocation in a steady tick.** The buffers live in a `Local` or a resource. A test with a
  counting allocator covers the steady tick.

### Bytes to the host

The encode system writes `OutboundPlayerPacket` values with `PacketTarget::PlayerSet` into
`ClientOutput.packets` of `DimOutput`. The payload is an owned buffer that moves; nothing is
shared between worlds. The author proposes this order, so that the bytes do not depend on
threads:

1. The workers of the encode system write into buffers of their own.
2. The system sorts the results by the wire id of the subject, then by the kind of packet: spawn
   bundle, update, removal.
3. The system appends the sorted results to `DimOutput`.

The host frames each payload once per compression threshold with `SharedFrames`. It appends the
frame to each recipient connection. The step that moves the first subject checks that a
`PlayerSet` target frames its payload once. If it does not, that step fixes it there.

### The host owns server-wide facts

The host owns the connections, the sessions, the latency and the tab list. A dimension world
reports the facts that only it knows through events in `DimOutput`: a player spawned, left or
changed its game mode. The host applies them to the tab list and sends the updates to all
connections. Join and leave messages come from the host to all players.

A client is believed to drop a player subject whose profile entry did not arrive first. No rule
states this yet. The author proposes this order on one connection: the host writes the entry of a new player to every
connection at the join, before it forwards the first `DimOutput` that holds the spawn of that
player. A new connection gets the full list at its login, before its first `DimOutput`.
A connection is one ordered stream, so the entry is always first.

### Held columns are a player component

The fact "this client holds this column" lives in `HeldColumns` on the player in its dimension
world. The pairing system reads it there. The host does not keep it.

The column pipeline is other work: one pipeline sends the visible area once and holds only the
simulated area. The host `ColumnViews` and the column stream in `mcrs_engine_muxer` move with
that work. This RFD needs only the component and its one writer. Open question 3 asks for the
order of the two moves.

### Ids

- **Player ids.** The host gives each player its id from the session. The id stays the same
  across a respawn and a dimension change.
- **Other ids.** Each dimension world allocates the ids of its other entities from a range of
  its own. A world never waits for an id, so `MotionHold` goes. The author proposes ranges that
  are disjoint between worlds and from player ids. Open question 1 asks how the host sizes and
  renews a range.
- **Serverbound ids.** `NetworkIds` maps a wire id to an entity inside the dimension world. It
  stays.

### Dimension change

A dimension change keeps the id of the player and the order fence that exists today:

1. The old world despawns the player. Its viewers get a removal. The old world reports the
   departure in `DimOutput`.
2. The host writes all bytes of the old world for that connection, then the respawn packet.
3. The host forwards bytes of the new world to that connection only after step 2.
4. The new world spawns the player with the same id and an empty `HeldColumns`. Pairing starts
   from there.

The fence covers all packets, not only entity packets. The kick of a stalled writer stays as it
is.

### Crate map

This map is a proposal of the author. It adds no crate.

- `mcrs_minecraft_replication_codec` (no Bevy) keeps the packet functions: the step of a mob
  tracker, the choice of a move packet, the spawn bundles, the list packets. It loses
  `EntityCodec`, `HoldSet`, `DeltaBase` per tier, `PlayerList` policy and the throttle state. It
  takes the wire helpers that it needs from `mcrs_minecraft_replication`.
- `mcrs_minecraft_engine_entity_motion_replication` (engine) holds `Viewers`, the last-sent
  component, the index by column, the pairing system and the encode system.
- The host crates keep the tab list, the latency and the framing. They lose the Muxer stage.

A rename of `mcrs_minecraft_engine_entity_motion_replication` is not part of this RFD.

## What is deleted

By the end of the migration these go. A re-export of an old path is not a deletion.

| Item | Crate or file |
|---|---|
| `Muxer`, `Muxers`, planner, viewer, subscription, tile reach, tile stream, view | `mcrs_engine_muxer`; the whole crate goes when the column stream moves |
| `TileDelta`, `TileDeltas`, `TileBlob`, tiers, `ReplicationCodec` | `mcrs_engine_tile_delta`, the whole crate |
| `ReplicationData`, `PlayerData`, `MobReport` | `mcrs_minecraft_replication`, the whole crate |
| `EntityCodec`, `HoldSet`, `DeltaBase` per tier, `MobTrackers` throttle state, the policy of `PlayerList` | `mcrs_minecraft_replication_codec` |
| `EntityReplication`, `MuxerStage`, `MuxerLink`, `TileDeltaLog`, the Muxer plugin, the backlog | `mcrs_minecraft_engine_edge` |
| `ClientOutput.tiles` | `mcrs_minecraft_engine_channel` |
| `TileEvents`, `Replicated` | `mcrs_minecraft_engine_shared` |
| `MobNews`, `Departures`, `PublishedTile`, `MotionHold` | `mcrs_minecraft_engine_entity_motion_replication`, `mcrs_minecraft_engine_entity_motion_state` |
| `PendingPlayerSwings` | `mcrs_minecraft_engine_player_swing`; a message replaces it |
| Deviations TRK-DEV-004 and TRK-DEV-007 and their tests | `docs/spec/entity-tracking.md` and the tests that check them |
| The design note `docs/replication.md` | `docs/` |

`Placement` of `mcrs_engine_link` stays, because other stages use it.

## Migration

The cut of cells lands first. After it, a dimension is one world, and the host model has no
reason left. Each step below leaves one path. A step that changes behaviour says so, and it
names the rules that a second agent checks before the step merges.

1. **Ids without a hold.** Each dimension world gets its id range at creation. Deletes
   `MotionHold` and the grant on demand. Behaviour: none visible.
2. **Held columns on the player.** Add `HeldColumns` with its one writer. Coordinate with the
   column pipeline work. Deletes nothing yet; the host copy goes in step 7.
3. **Mobs, items and falling blocks in the dimension world.** Add `Viewers`, the last-sent
   component, the index, the pairing system and the encode system for these subjects. Deletes
   the mob path of the Muxer, `MobNews`, `Departures`, `PublishedTile` and the throttle. Behaviour:
   the range is capped by the view distance, a pair waits for the column, and a slow client no
   longer loses moves. Rules: TRK-RNG-001 to TRK-RNG-004, TRK-UPD-001 to TRK-UPD-017.
4. **Players in the dimension world.** Players use the same systems. Deletes the player path of
   the Muxer, `EntityCodec`, `HoldSet`, `DeltaBase` per tier, the tiers, the cap, the budget,
   `EntityReplication`, `Replicated`, `TileEvents`, `PendingPlayerSwings` and TRK-DEV-004 and
   TRK-DEV-007. After this step, no entity uses the first model. Behaviour: pairing by range,
   every player in range at its full rate. Rules: TRK-RNG-001 to TRK-RNG-004, TRK-SPN-001,
   TRK-SPN-002, and new rules for the profile entry before a spawn and for the update interval of
   a player subject, written first.
5. **The tab list in the host, as the game does.** The host lists all players of the server and
   sends the latency at the period of the game. The events of `DimOutput` feed it. Deletes the
   nearest-80 policy, the linger, the period of 1200 ticks and the player count in the header.
   Behaviour: the tab list matches the game. Rules: new rules for the scope of the list, the
   latency period and the join and leave messages, written first.
6. **Delete the intermediate form.** Deletes `mcrs_engine_tile_delta`, `mcrs_minecraft_replication`,
   `ClientOutput.tiles`, `MuxerStage`, `MuxerLink`, `TileDeltaLog` and `ReplicationCodec`. A
   refactor: no behaviour changes.
7. **Delete the host column copy.** When the column pipeline moved the column stream and
   `ColumnViews`, delete `mcrs_engine_muxer` and `docs/replication.md`. The pull request moves
   this RFD to committed and updates the page of the subsystem on the site.

Steps 1 and 2 can run in parallel. Step 3 needs steps 1 and 2. Step 4 needs step 3. Step 5 can
run after step 4. Step 7 waits for the column pipeline.

## What is dropped

The maintainer dropped these behaviours from the default. Each one can come back later as an
optional plugin, after a measurement shows the need and the maintainer chooses it by the
procedure of RFD 2. Below the limit of such a plugin, the result must equal the game.

- Distance tiers for players, and their per-tier bases and keyframes.
- The cap of visible players and the layers by rank.
- The byte budget per viewer and its accumulator.
- The pairing of players by a square of tiles.
- The throttle of a slow connection that drops mob moves and resends state later.
- The tab list of the 80 nearest players per dimension, the linger and the latency period of
  1200 ticks.
- The off-tick stage for entities, inline or on a thread.

Planned items that were never built are not part of this design: pinned subjects, spawn bundles
by distance, density control, edges as processes, a parallel Muxer.

## Issues

- **#102 closes.** Its premise is superseded: the dimension world, not the edge, chooses the
  recipients, by range and held columns. Its goals remain: one tracking path, the range from the
  type, real moves. Steps 3 and 4 meet them.
- **#155 closes.** Its premise of a subscription by chunk in the edge core is superseded. Its
  goal remains: a broadcast is encoded once and framed once. The encode system and
  `SharedFrames` meet it. The pull request of step 4 shows the counter test.
- **#156 is reframed.** The default is the game. A visibility budget becomes a possible plugin.
  Its issue asks for a measurement first, and names the result that would justify the plugin.
- **Affected:** #784 (the tracker without the engine: the packet functions are that API), #157
  (the measurement of player info), #163 (the edge as a process: the host keeps framing and
  encryption), #787 (the order of block packets with entity packets: both now come from the
  dimension world).

## Options not chosen

- **Keep the host model with the defaults of the game.** It keeps the second world model, the
  five viewer lists and the intermediate form. It changes only the numbers.
- **Keep the throttle as an optional plugin now.** It adds a second mode with its own test
  against the game. No measurement asks for it.
- **A codec trait that does not know the game.** `ReplicationCodec` has one production
  implementation. The crates that name it already depend on game keys. Concrete functions are
  enough.
- **Keep the off-tick stage.** With replication in the projection phase, the stage holds no
  entity work. No measurement asks for a thread.
- **One last-sent state per pair.** It costs memory for each pair. The game does not need it,
  because a new viewer starts from a spawn bundle.

## Risks

- **Tick cost.** Pairing and encoding now run inside the tick of a dimension. The work follows
  change, but a crowd that moves at once costs time in that tick. A bench with many moving
  players in one dimension measures it in step 4.
- **Bandwidth in a crowd.** Without tiers and a budget, a large crowd costs each viewer more
  bytes. This is the cost of parity. A plugin answers it when a measurement asks.
- **The column move.** Step 2 and the column pipeline both touch the held columns. Two writers
  of `HeldColumns` would be a defect.

## Open questions

Each question has a recommended answer from the author.

1. **The id range of a dimension world.** How large is it, and how does the world get the next
   one without a wait? Recommended: a range of 2^24 even ids at creation. The world asks for the
   next range through `DimOutput` when it has used half of the current one. Must ranges be
   disjoint between worlds, or only from player ids, since a client sees one dimension behind the
   fence? Recommended: disjoint, because a log or a cross-world message then names one entity.
2. **The index of subjects by column.** Does pairing reuse `BodyGrid` of physics, or keep its
   own index? Recommended: its own index. `BodyGrid` is rebuilt each pass, and pairing needs only
   the changes.
3. **The order of the column moves.** Does `HeldColumns` land before the column pipeline, or
   with it? Recommended: with it, so that the component has one writer from its first commit.
4. **A separate writer lane for entity bytes.** The network crate has a deferred lane, and the
   host flushes entity bytes before a departure. Does entity replication keep a lane of its own?
   Recommended: no. One ordered stream per connection, with the fence of a dimension change,
   is what the game does. The deferred lane stays only if another user needs it.
5. **A subject at rest.** TRK-DEV-006 lets a subject at rest send nothing. The game sends a zero
   move periodically. The maintainer did not decide this deviation. Recommended: keep it until a
   check against the game shows that the client sees a difference.

## Maintainer determination

The maintainer accepted these points on 2026-12-16.

1. One world per dimension stays. Each dimension world is a sub-app with its own thread.
2. Cells go first. A dimension is simulated as one world. A later split by shards stays possible
   because gameplay state lives on the entities and columns of the dimension world, and only
   `DimInput` and `DimOutput` cross a world.
3. Replication runs in the dimension world: components for viewers and for the last-sent state,
   one pairing system, one encode system. The host `Muxer`, `EntityCodec`, `ReplicationCodec`
   and the off-tick stage go.
4. The defaults are those of the game: the tracking range of the type within the view distance.
   No tiers, cap, budget, square of 4 tiles, throttle, list of the 80 nearest or latency of 60
   seconds.
5. The host owns the connections, the sessions, the latency and the tab list. `DimOutput`
   feeds it.
6. The held columns of a client are a player component in its dimension world.
7. The host gives player ids, stable across dimensions. Each dimension world allocates the other
   ids from its own range. `MotionHold` goes.
8. Encode once and frame once stay.
9. #102 and #155 close with this work. #156 is reframed: a budget is a possible plugin, after a
   measurement.

## What would reopen this

- A bench of step 4 where pairing and encoding of a crowd in one dimension exceed the tick
  budget of that dimension.
- A measurement where the bytes per viewer of a realistic crowd exceed what a client connection
  carries. That result is the case for the plugin of #156, not for a return of the host model.
- A need to see across a boundary of worlds, such as a split of one dimension into shards. Then
  the seam is designed once, from the gameplay that exists at that time.

## Objections

The review pass of RFD 1 has not run. A second agent that did not write this RFD reads it
before the maintainer weighs it. Its objections go here.

## References

- RFD 1: Requests for Discussion. `docs/rfd/0001-requests-for-discussion.md`.
- RFD 2: Mission, principles and values, the procedure for a deliberate difference.
  `docs/rfd/0002-mission-principles-values.md`.
- RFD 6: The host and dimension boundary. `docs/rfd/0006-host-dimension-boundary.md`.
- RFD 51: Crate boundaries by capability. `docs/rfd/0051-crate-boundaries.md`.
- The specification of entity tracking. `docs/spec/entity-tracking.md`.
- The design note that this RFD replaces. `docs/replication.md`.
- Pull request #1277: a dimension is one world.
- Issues #102, #155, #156, #157, #163, #784, #787.
