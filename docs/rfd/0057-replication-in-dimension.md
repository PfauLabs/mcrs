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
- **Last-sent state**: the values of a subject that its viewers received last. It includes the
  position base. A delta move, a change of entity data and an attribute update compare with it.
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
| `mcrs_engine_tile_delta` | 208 lines: tile delta, tier, tile blob, `ViewerId`, the trait `ReplicationCodec`. The column path also imports `ViewerId` | `wc -l`; `grep -rn ViewerId crates/engine/host/mcrs_minecraft_engine_edge/src/column_views.rs` |
| `mcrs_minecraft_replication` | 316 lines: the reports `ReplicationData`, `PlayerData`, `MobReport`; and `SpawnLook`, `MobSignal`, `AttributeState`, `PlayerEntries`, `Pose`, `record`, `wire_id`, which vanilla crates and tests import | `grep -rn 'mcrs_minecraft_replication::' crates` |
| `mcrs_minecraft_replication_codec` | 4810 lines, no Bevy. `entity_codec.rs` 1407, `mob_tracker.rs` 989, `mob_trackers.rs` 679, `player_list.rs` 530, `delta_base.rs` 326 | `wc -l`; `[dependencies]` of its `Cargo.toml` |
| Tab list, join and leave today | `EntityCodec` sends the profile entry before a player spawn, the roster, the latency and the join and leave messages. `TileEvents` and `Replicated` feed it. `AnnounceJoin` marks a login | `entity_codec.rs`; `publish_player_tiles.rs` |
| Host edge, entity part | `entity_replication.rs` 182, `muxer_plugin.rs` 56, `backlog.rs` 51. `muxer_stage.rs` 390 and `muxer_link.rs` 239 also carry columns | `wc -l crates/engine/host/mcrs_minecraft_engine_edge/src/*.rs` |
| Host edge, column part | `column_views.rs` 898 holds the held columns of each session. The batch acknowledgement arrives at the host | same |
| Dimension world, entity part | `tile_events.rs` 67, `replicated.rs` 17, `mob_news.rs` 111, `departures.rs` 54, `published_tile.rs` 12, `hold_unseen.rs` 23 | `wc -l` |
| Pairing of players | `VIEW_RADIUS = TileRadius::new(4, 0, 4)` | `grep -n VIEW_RADIUS crates/engine/host/mcrs_minecraft_engine_edge/src/entity_replication.rs` |
| Tiers, cap, budget | `REACH = [32, 64, 128]`, `CAP = 200`, `BUDGET = 32 * 1024 / 20`, intervals `[2, 4, 10, 20]` | `grep -n const crates/engine/core/mcrs_engine_muxer/src/planner.rs crates/engine/core/mcrs_engine_tile_delta/src/tier.rs` |
| Player list | `LISTED_CAP = 80`, `ENTRY_LINGER_TICKS = 600`, `LATENCY_INTERVAL_TICKS = 1200` | `grep -n const .../replication_codec/src/player_list.rs` |
| Throttle | `BEHIND_BYTES = 512 KiB`, `CLEAR_BYTES = 64 KiB` | `grep -n const .../edge/src/backlog.rs` |
| Kick of a stalled writer | 30 s above `STALLED_WRITER_BYTES`, or `MAX_UNSENT_BYTES` = 256 MiB | `grep -n 'STALLED\|MAX_UNSENT' crates/engine/host/mcrs_minecraft_engine_bridge/src/bridge.rs` |
| Entity bytes today | `PacketPayload::Replication` becomes `QueuedPacket::Records` and goes to `append_deferred` per connection, a separate lane. Only `Encoded` payloads reach `append_shared` and `SharedFrames` | `crates/engine/host/mcrs_minecraft_engine_bridge/src/bridge_queue.rs`, `bridge.rs` |
| The fence of a target | `SinglePlayer` checks the session and the epoch of the placement. `PlayerSet` checks neither | `bridge.rs`, the match on `PacketTarget` |
| Ids | Players take odd ids from the session. Other entities take even ids from a range that the host grants at the creation of a world and on request. `wire_id` truncates the id to 32 bits without a check | `network_id.rs`, `entity_ids.rs`, `sub_app_builder.rs`, `wire_id.rs` |
| `MotionHold` | The server freezes an entity without an id. The client uses the same marker to keep an entity out of the motion step | `grep -rn MotionHold crates` |
| View distance | `PlayerViewDistance` stores the request of the client, not clamped. No crate implements the property `entity-broadcast-range-percentage` | `chunk_view.rs`; `grep -rn broadcast crates` |

Facts about the game enter this RFD as rules of the specifications. A model wrote them, so they
describe the game and do not prove it. Before a step changes behaviour, an agent that did not
write the rule checks each rule that the step names against the game, with the tools of
`docs/spec/README.md`. The rules that this RFD uses:

- **TRK-RNG-001.** Let `r` be the client tracking range of the type in columns, and `r'` the
  largest of `r` and the ranges of the passengers. Let `p` be the server property
  `entity-broadcast-range-percentage`, 100 by default. Let `d` be the requested view distance of
  the viewer, clamped to `[2, server view distance]`. The range is
  `R = min(floor(p × 16 × r' / 100), 16 × d)`.
- **TRK-RNG-002.** A pair exists when the subject is not the own player, `Δx² + Δz² ≤ R²`, and
  the client holds the column of the subject.
- **TRK-RNG-003.** The server can check the conditions at times other than those of the game.
- **TRK-RNG-004.** The spawn bundle goes out only after the column reached the viewer.
- **TRK-SPN-001, TRK-SPN-002.** The spawn bundle carries the position base of the tracker. A
  viewer that pairs later gets the base, and the next update moves it from the base.
- **TRK-UPD-001 to TRK-UPD-017.** The updates of a subject from its last-sent state, and their
  order: signals before the update, the velocity of a hurt subject after it (DMG-NET-003,
  DMG-NET-004).
- **TRK-UPD-016.** A subject at rest sends a zero move and a position sync at fixed counts.
- **PLD-DTH-002, PLD-NET-005.** A dead player is removed from its viewers at death time 20. At a
  respawn, also in the same dimension, a viewer gets the removal first, then the spawn bundle with
  the same id.
- **IEN-NET-004.** The pickup of an item comes before its removal.

These statements about the game are not rules yet and are not checked: all players of the
server are in the tab list; a client drops a player subject whose profile entry did not arrive
first; the period of the latency update; the update interval of a player subject; join and leave
messages go to all players; the order of the profile removal and the entity removal at a leave.
The step that depends on each one gets a rule first.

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
| `Viewers` | a subject | materialized derived state of positions, view distances, held columns and visibility | the pairing system | a sorted small vector of viewer entities with their sessions |
| last-sent state | a subject | authoritative: what the clients of its viewers hold, the position base included | the encode system | one value for each subject, shared by all its viewers, as the game does |
| entity data entries | a subject | derived state, written by the crate that knows the type | vanilla or engine systems of that type | the wire-ready entries; the encode system compares them with the last-sent entries |
| `HiddenPlayer` | a player | authoritative | the death and respawn systems | exists today |
| `HeldColumns` | a player | authoritative: what the client holds | the system that sends columns | a set of column positions |
| view distance | a player | authoritative | the serverbound client settings | `PlayerViewDistance`, which exists |

The game keeps one last-sent state for each subject, not one for each pair. A new viewer gets
the spawn bundle from the position base, and the update of the same tick moves it from there, as
TRK-SPN-002 states. The tiers need one base per tier today; without tiers, one base is enough.

The entity data entries are the extension point for types. The engine has no vanilla behaviour,
so it cannot know an item stack or a block state. A vanilla crate writes the entries of its type
into the component. The encode system reads only the component.

### One pairing system

The pairing system applies TRK-RNG-001 and TRK-RNG-002 to every subject. Players, mobs and items
use one rule. The range comes from the type table of the specification. The system clamps the
view distance when it reads it, because `PlayerViewDistance` keeps the request. The percentage
is a setting of the replication plugin, 100 by default.

A hidden player pairs with no viewer. A player that respawns in the same world, or becomes
visible, starts its pairs again: each viewer gets the removal first and then the spawn bundle
with the same id (PLD-NET-005).

Work follows change, as AGENTS.md asks. TRK-RNG-003 lets the server check at other times. The
author proposes that the system checks a pair when one of these changes:

- the subject moves to another section;
- the viewer moves to another section, or changes its view distance;
- the held columns of the viewer change;
- the visibility of a player changes;
- a subject spawns or despawns, or a viewer joins or leaves the world.

The system finds the candidates in an index of subjects by column. The index has one owner and
changes only when a subject changes column. The index is a resource of the dimension world.
`BodyGrid` of physics is not the index: physics rebuilds it each pass by 32-block tiles, and
pairing needs columns and changes only.

**Removal paths.**

- A subject that despawns: an observer on the removal of its replicated component moves its
  `Viewers` into the removal queue of the tick.
- A pair that ends: the pairing system puts the subject into the removal queue of the viewer.
- A viewer that leaves the world: its client needs no removal. The viewer keeps the section of
  its last pairing in a component. The pairing system reads the subjects near that section from
  the index and drops the viewer from their `Viewers`.

### One encode system

The encode system runs in parallel over the subjects that have at least one viewer and are due:
the subject changed, has a signal, has a new viewer, or reached the refresh count of
TRK-UPD-016. Due subjects at rest wait in a queue keyed by their next refresh tick, so the work
is in proportion to the due subjects, not to the population. For each subject, the system calls
the packet functions of `mcrs_minecraft_replication_codec` with borrowed components and the
last-sent state. The functions take `&` data and a caller's buffer. They hold no copy of ECS
data.

- **Encode once.** The update of a subject is encoded once and goes to all its viewers. The
  spawn bundle of a subject is encoded once in a tick, from the position base, and goes to all
  its new viewers.
- **Temporal facts.** Swings, hurt, death, pickup and entity events are messages in the
  dimension world. The encode system reads them and sends each to the viewers of its subject. A
  swing also goes to the own player where the specification says so.
- **Own client.** The state of the own player for its own client keeps its separate path: pose
  entries, own attributes, health. It writes `OutboundPlayerPacket` once, not also an
  intermediate form.

**The order on one connection.** The author proposes this order for each viewer in a tick:

1. the signals that come before a removal: death event, pickup (PLD-DTH-002, IEN-NET-004);
2. one removal packet for the subjects that the viewer lost;
3. for each subject in the order of its wire id: its signals, then its spawn bundle or its
   update, then the velocity of a hurt subject (TRK-UPD order, DMG-NET-003, DMG-NET-004).

Removal before spawn gives PLD-NET-005 for one id. The workers of the encode system write into
buffers of their own. The system sorts the results by this key and appends them to `DimOutput`.
The bytes then do not depend on threads.

### Bytes to the host

The entity bytes reach the host as an encoded payload in `ClientOutput.packets` of `DimOutput`.
The payload goes through `append_shared`, so `SharedFrames` frames it once per compression
threshold. It does not go through `append_deferred`. The step that moves the last subject deletes
`PacketPayload::Replication`, `QueuedPacket::Records` and `append_deferred`. Nothing is shared
between worlds: the payload moves.

The recipients carry the fence. Each recipient is a pair of session and placement epoch, as
`SinglePlayer` has today. The bridge drops a recipient whose epoch is stale. Without this check,
an output of the old world that is in flight could reach a client after its respawn into the new
world. The author proposes a new target for this, a list of session and epoch pairs; it replaces
`PlayerSet` for entity bytes.

**Allocation.** The payloads and the recipient lists move to the host, so a `Local` of the
dimension world cannot keep them. The author proposes one byte buffer and one recipient vector
per tick for all entity output. The encode system writes all payloads into the buffer and splits
it into slices without a copy. The count of allocations per tick is then two and does not grow
with subjects or viewers. AGENTS.md asks for no allocation in a steady tick, so this needs the
grant of the maintainer, with a measurement. Open question 2 holds this.

### The host owns server-wide facts

The host owns the connections, the sessions, the latency and the tab list. A dimension world
reports the facts that only it knows through events in `DimOutput`. Each event has a cause:

| Event | Causes |
|---|---|
| a player entered the world | login, dimension change, respawn |
| a player left the world | disconnect, dimension change, respawn |
| a player changed its game mode | — |

The host sends a join message only for a login, and a leave message only for a disconnect. A
dimension change or a respawn changes no entry of the tab list. The host applies game mode
changes to the tab list and sends them to all connections.

A client is believed to drop a player subject whose profile entry did not arrive first. No rule
states this yet. The author proposes this order on one connection: the host writes the entry of
a new player to every connection at the login, before it forwards the first `DimOutput` that
holds the spawn of that player. A new connection gets the full list at its login, before its
first `DimOutput`. At a disconnect, the order of the profile removal and the entity removal waits
for its rule. A connection is one ordered stream, so the host controls both orders.

### Held columns are a player component

The fact "this client holds this column" lives in `HeldColumns` on the player in its dimension
world. The pairing system reads it there. The host does not keep it.

A column counts as held when the dimension world emits its packet into `DimOutput`. The spawn
bundle of a subject in that column comes later in the same ordered stream, so TRK-RNG-004 holds.
This needs the column sender and its pacing in the dimension world, with the batch
acknowledgement routed there as a serverbound packet. That move is the column pipeline work:
it sends the visible area once and holds only the simulated area. `HeldColumns` lands with it and
has one writer from its first commit. No mirror of the host copy is made.

Until then, pairing has no column condition. This is how the build pairs today. TRK-DEV-004 then
keeps only this part, and the column step deletes it.

### Ids

- **Player ids.** The host gives each player its id from the session. The id stays the same
  across a respawn and a dimension change.
- **Other ids.** Each dimension world allocates the ids of its other entities from a range of
  its own. A world never waits for an id. The server stops using `MotionHold` for ids. The client
  keeps the marker for its motion step.
- **Width.** An id fits the 32-bit wire id. The allocator checks the width, and `wire_id` returns
  an error instead of a truncation.
- **Serverbound ids.** `NetworkIds` maps a wire id to an entity inside the dimension world. It
  stays.

Open question 1 holds the allocation.

### Dimension change

A dimension change keeps the id of the player and the order fence:

1. The old world despawns the player. Its viewers get a removal. The old world reports the
   departure in `DimOutput`.
2. The host writes all bytes of the old world for that connection, then the respawn packet. The
   epoch of the placement changes.
3. The bridge drops each later output of the old world for that connection by its stale epoch.
4. The new world spawns the player with the same id and an empty `HeldColumns`. Pairing starts
   from there.

The fence covers all packets, not only entity packets. The kick of a stalled writer stays as it
is.

### Crate map

This map is a proposal of the author. It adds no crate.

- `mcrs_minecraft_replication_codec` (no Bevy) keeps the packet functions: the step of a mob
  tracker, the choice of a move packet, the spawn bundles, the list packets. It takes the value
  types of `mcrs_minecraft_replication` that the functions read: `AttributeState`,
  `PlayerEntries`, `Pose`, `record`, `wire_id`. It loses `EntityCodec`, `HoldSet`, `DeltaBase`
  per tier, the policy of `PlayerList` and the throttle state.
- `mcrs_minecraft_engine_entity_motion_replication` (engine) holds `Viewers`, the last-sent
  component, the entity data entries component, the index by column, the pairing system and the
  encode system. It takes `SpawnLook` and `MobSignal` as a component and a message, so that a
  vanilla crate writes them without a dependency on the codec.
- The host crates keep the tab list, the latency and the framing. They lose the entity part of
  the Muxer stage.

A rename of `mcrs_minecraft_engine_entity_motion_replication` is not part of this RFD.

## What is deleted

By the end of the migration these go. A re-export of an old path is not a deletion.

| Item | Crate or file |
|---|---|
| `Muxer`, `Muxers`, planner, viewer, subscription, tile reach, tile stream, view | `mcrs_engine_muxer`; the whole crate goes when the column stream moves |
| `TileDelta`, `TileDeltas`, `TileBlob`, tiers, `ReplicationCodec`, `ViewerId` | `mcrs_engine_tile_delta`, the whole crate, in the column step |
| `ReplicationData`, `PlayerData`, `MobReport` | `mcrs_minecraft_replication`; the crate goes when its other types moved |
| `EntityCodec`, `HoldSet`, `DeltaBase` per tier, `MobTrackers` throttle state, the policy of `PlayerList` | `mcrs_minecraft_replication_codec` |
| `EntityReplication`, `TileDeltaLog`, the Muxer plugin, the backlog | `mcrs_minecraft_engine_edge` |
| `MuxerStage`, `MuxerLink` | `mcrs_minecraft_engine_edge`, in the column step |
| `PacketPayload::Replication`, `QueuedPacket::Records`, `append_deferred` and the deferred lane | `mcrs_minecraft_engine_bus`, `mcrs_minecraft_engine_bridge`, `mcrs_minecraft_network` |
| `ClientOutput.tiles` | `mcrs_minecraft_engine_channel` |
| `TileEvents`, `Replicated` | `mcrs_minecraft_engine_shared` |
| `MobNews`, `Departures`, `PublishedTile`, `hold_unseen` | `mcrs_minecraft_engine_entity_motion_replication` |
| The id grant on request and `EntityIdRanges`, if open question 1 takes the recommendation | `mcrs_minecraft_engine_cells`, `mcrs_minecraft_engine_dimension` |
| `PendingPlayerSwings` | `mcrs_minecraft_engine_player_swing`; a message replaces it |
| TRK-DEV-007, and TRK-DEV-004 in two parts | `docs/spec/entity-tracking.md`, with the tests that check them |
| The design note `docs/replication.md` | `docs/` |

`Placement` of `mcrs_engine_link` stays, because other stages use it.

### Edits to `docs/spec/entity-tracking.md`

The specification names `docs/replication.md`. These edits remove each reference before the note
goes:

- the terms viewer, subject, tile, tier, delta base and spawn bundle get their own definitions;
- the even ids of the section on ids follow the allocation of this RFD;
- TRK-RNG-003 loses the choice of pairing by tiles and the cap and budget text;
- the update of a player subject loses the reference to the tiers;
- the row on the ground flag of a player subject names the codec of this RFD;
- TRK-DEV-006 goes (section "A subject at rest").

## Migration

The cut of cells lands first. After it, a dimension is one world, and the host model has no
reason left. Each step below leaves one path. A step that changes behaviour says so, and it
names the rules that a second agent checks before the step merges.

1. **Ids in the dimension world.** Each world allocates its other ids without a wait, by the
   answer to open question 1. `wire_id` checks the width. The server stops using `MotionHold`
   for ids. Behaviour: none visible.
2. **The tab list in the host, as the game does.** The host lists all players of the server,
   sends the profile entry before the first spawn, sends the latency at the period of the game
   and sends join and leave messages to all players. The events of `DimOutput`, with their
   causes, feed it. Deletes the nearest-80 policy, the linger, the period of 1200 ticks, the
   player count in the header and the roster in `EntityCodec`. Behaviour: the tab list matches
   the game. Rules: new rules for the scope of the list, the profile entry before a spawn, the
   latency period, and the causes and order of join and leave, written first.
3. **Mobs, items and falling blocks in the dimension world.** Add `Viewers`, the last-sent
   component, the entity data entries, the index, the pairing system, the encode system and the
   new target with epochs. Migrate `mcrs_minecraft_vanilla_item_entity`,
   `mcrs_minecraft_vanilla_falling_block` and the engine mob systems to the entries and the
   messages. Deletes the mob path of the Muxer, `MobNews`, `Departures`, `PublishedTile`, the
   throttle and the backlog. Behaviour: the range is capped by the view distance; a slow client
   no longer loses moves; a subject at rest refreshes as the game does. Rules: TRK-RNG-001,
   TRK-RNG-002 without the column condition, TRK-SPN-001, TRK-SPN-002, TRK-UPD-001 to
   TRK-UPD-017, IEN-NET-004.
4. **Players in the dimension world.** Players use the same systems. Deletes the player path of
   the Muxer, `EntityCodec`, `HoldSet`, `DeltaBase` per tier, the tiers, the cap, the budget,
   `EntityReplication`, `Replicated`, `TileEvents`, `PendingPlayerSwings`, TRK-DEV-007 and the
   tile part of TRK-DEV-004. Deletes `PacketPayload::Replication`, `QueuedPacket::Records` and
   `append_deferred`, because no entity uses them. After this step, no entity uses the first
   model. Behaviour: pairing by range; every player in range at its full rate; hidden and
   respawned players by PLD-DTH-002 and PLD-NET-005. Rules: those of step 3, PLD-DTH-002,
   PLD-NET-005, DMG-NET-003, DMG-NET-004, and a new rule for the update interval of a player
   subject, written first. A bench with many moving players in one dimension runs before and
   after.
5. **Delete the entity intermediate form.** Deletes `ReplicationData`, `PlayerData`, `MobReport`,
   `ClientOutput.tiles`, `TileDeltaLog`, `ReplicationCodec` and the entity part of `MuxerStage`
   and `MuxerLink`. Moves the other types of `mcrs_minecraft_replication` and deletes the crate.
   A refactor: no behaviour changes.
6. **The column step.** With the column pipeline, the dimension world sends columns and writes
   `HeldColumns`. Pairing gets the column condition of TRK-RNG-002 and TRK-RNG-004. Deletes
   `ColumnViews`, the column stream, `MuxerStage`, `MuxerLink`, `mcrs_engine_tile_delta`,
   `mcrs_engine_muxer`, the rest of TRK-DEV-004, `docs/replication.md` and its references in the
   specification. The pull request moves this RFD to committed and updates the page of the
   subsystem on the site. Rules: TRK-RNG-002, TRK-RNG-004.

Step 1 and step 2 can run in parallel. Step 3 needs step 1. Step 4 needs steps 2 and 3. Step 5
needs step 4. Step 6 needs step 5 and the column pipeline.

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
  because a new viewer starts from the position base.
- **A mirror of the held columns before the column step.** It copies a host fact into the
  dimension world through `DimInput`, a second copy of one fact. Pairing without the column
  condition until the column step is the behaviour of today and needs no mirror.
- **Keep TRK-DEV-006.** The determination asks for the defaults of the game. The deviation has a
  visible case: a subject stays wrong on a client whose blocks differ from the server. Its reason
  cites the design note that this RFD deletes.

## Risks

- **Tick cost.** Pairing and encoding now run inside the tick of a dimension. The work follows
  change and due refreshes, but a crowd that moves at once costs time in that tick. The bench of
  step 4 measures it.
- **Bandwidth in a crowd.** Without tiers and a budget, a large crowd costs each viewer more
  bytes. This is the cost of parity. A plugin answers it when a measurement asks.
- **No backpressure.** Today the deferred lane drains only when the socket has room, and the
  throttle sheds mob moves. After step 4, the queue of a slow client grows. The kick of a stalled
  writer ends it: 30 s above `STALLED_WRITER_BYTES`, or at once above 256 MiB unsent. The memory
  per stalled connection is then at most 256 MiB, and the kick is the accepted result.
- **The column step waits for other work.** Until it lands, pairing has no column condition and
  the column path keeps the Muxer stage and `mcrs_engine_tile_delta`.

## Open questions

Each question has a recommended answer from the author.

1. **The allocation of ids in a dimension world.** Recommended: each world keeps its own counter
   over the even ids below 2^31. At the end it wraps and skips the ids that are live in
   `NetworkIds`. The host grants nothing, so the grant, `EntityIdRanges` and the request through
   `DimOutput` go. Ids of two worlds can then be equal. The client sees one dimension behind the
   epoch fence, so this is safe for the protocol. A log or a message across worlds names a
   dimension and an id. This reads "its own range" of determination 7 as the whole even space of
   each world. The maintainer confirms that reading. The other answer is disjoint ranges from a
   host grant: it keeps a host counter and a renewal round trip, and 32-bit ids limit it to 128
   ranges of 2^24.
2. **The allocation of the entity output.** Recommended: one byte buffer and one recipient vector
   per tick, moved to the host, as section "Bytes to the host" says. It needs the grant of the
   maintainer, with the measurement of step 4. The other answer returns the buffers through
   `DimInput`; it adds a second path for buffers and is worth it only if the measurement asks.
3. **The setting of the broadcast percentage.** Recommended: a field of the replication plugin,
   100 by default, read by the pairing system. The server settings fill it.

## Maintainer determination

The maintainer accepted these points on 2026-12-16.

1. One world per dimension stays. Each dimension world is a sub-app with its own thread.
2. Cells go first. A dimension is simulated as one world. A later split by shards stays possible
   because gameplay state lives on the entities and columns of the dimension world, and only
   `DimInput` and `DimOutput` cross a world.
3. Replication runs in the dimension world: components for viewers and for the last-sent state,
   one pairing system, one encode system. The host `Muxer`, `EntityCodec`, `ReplicationCodec`
   and the off-tick stage go.
4. The defaults are those of the game: the tracking range of TRK-RNG-001, which is the range of
   the type within the view distance. No tiers, cap, budget, square of 4 tiles, throttle, list of
   the 80 nearest or latency of 60 seconds.
5. The host owns the connections, the sessions, the latency and the tab list. `DimOutput`
   feeds it.
6. The held columns of a client are a player component in its dimension world.
7. The host gives player ids, stable across dimensions. Each dimension world allocates the other
   ids from its own range. `MotionHold` goes.
8. Encode once and frame once stay.
9. #102 and #155 close with this work. #156 is reframed: a budget is a possible plugin, after a
   measurement.

Two points of the text read these determinations, and the maintainer confirms them. Point 7: the
server stops using `MotionHold`, and the client keeps it for its motion step. Point 4: a subject
at rest follows the game, so TRK-DEV-006 goes.

## What would reopen this

- A bench of step 4 where pairing and encoding of a crowd in one dimension exceed the tick
  budget of that dimension.
- A measurement where the bytes per viewer of a realistic crowd exceed what a client connection
  carries. That result is the case for the plugin of #156, not for a return of the host model.
- A measurement where the memory of stalled connections without backpressure is a problem
  before the kick.
- A need to see across a boundary of worlds, such as a split of one dimension into shards. Then
  the seam is designed once, from the gameplay that exists at that time.

## Objections

A second agent that did not write this RFD read it against the code at `8de506f690`. It found
20 problems and judged the open questions. The author checked each one against the code.

Accepted, and changed in the text:

1. Step order: the roster, the profile entry and the join messages live in `EntityCodec`, so the
   host tab list now comes before the players move (step 2).
2. The column path imports `ViewerId` and travels through `MuxerStage` and `MuxerLink`. These now
   go in the column step.
3. `PlayerSet` has no epoch check. The new target carries session and epoch for each recipient.
4. The spawn bundle comes from the position base, not the current state (TRK-SPN-002).
5. Hidden and dead players, and a respawn in the same world, now have a pairing condition and a
   path (PLD-DTH-002, PLD-NET-005).
6. The order per viewer is now defined: signals before a removal, removals, then per subject
   signals, spawn or update, velocity.
7. The removal paths at a despawn and at the leave of a viewer are now named.
8. The client uses `MotionHold`. Only the server stops using it.
9. `wire_id` truncates to 32 bits. The allocator checks the width.
10. The grant at creation exists. Open question 1 now proposes a counter per world.
11. and 12. A mirror of the held columns is refused; pairing has no column condition until the
    column step, and the step graph says so.
13. The entity bytes go through the deferred lane today. The text names the encoded payload and
    the step that deletes the lane.
14. The loss of backpressure is now a risk with its bound.
15. Each type of `mcrs_minecraft_replication` now has a home.
16. The entity data entries are the extension point for types, and step 3 names the vanilla
    crates.
17. The output allocates per tick. Open question 2 holds the grant.
18. The edits to `docs/spec/entity-tracking.md` are now listed.
19. TRK-RNG-001 is stated in full, and the pairing system clamps the view distance.
20. The events of `DimOutput` carry a cause, and the order at a leave waits for its rule.

On the open questions of the first version: the reviewer agreed with an own index (now in the
proposal), with columns that land with the column pipeline (now in the proposal), and with no
separate lane (now in the proposal). It disagreed with disjoint ranges; open question 1 takes its
counter per world. It disagreed with keeping TRK-DEV-006; the text now follows the game.

Rejected: none. The author keeps one part of finding 17 open: the reviewer offered three answers,
and the choice needs the maintainer.

A change to the proposal after the pass needs a new pass. This version has not had one.

## References

- RFD 1: Requests for Discussion. `docs/rfd/0001-requests-for-discussion.md`.
- RFD 2: Mission, principles and values, the procedure for a deliberate difference.
  `docs/rfd/0002-mission-principles-values.md`.
- RFD 6: The host and dimension boundary. `docs/rfd/0006-host-dimension-boundary.md`.
- RFD 51: Crate boundaries by capability. `docs/rfd/0051-crate-boundaries.md`.
- The specifications of entity tracking, player death, entity damage and item entities.
  `docs/spec/entity-tracking.md`, `docs/spec/player-death.md`, `docs/spec/entity-damage.md`,
  `docs/spec/item-entity.md`.
- The design note that this RFD replaces. `docs/replication.md`.
- Pull request #1277: a dimension is one world.
- Issues #102, #155, #156, #157, #163, #784, #787.
