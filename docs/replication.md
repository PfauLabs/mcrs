# Entity Replication at Scale

This document describes how the Muxer sends the entities of a world to its clients. The target is
10,000 players in one world, with the vanilla client and the vanilla protocol. The design changes
only the server.

The Muxer, the links and the placements stay as `mcrs_engine_muxer` and `mcrs_engine_link`
define them. The engine does not know Minecraft: the game supplies the codec (section 7.3).

---

# 1. Terms

```text
Viewer
    A client that receives entities from the Muxer.

Subject
    An entity that a viewer can receive. Each player is a subject for the other players.

Visible set
    The subjects that a viewer has on its client at one time.

Track radius
    The distance from a viewer inside which a subject can enter the visible set.

Tile
    A square of columns. The tile is the unit of entity interest. One cell owns each tile.

Tile delta
    The entity events of one tile in one tick: spawn, move, data, enter, leave, despawn.

Tile stream
    The snapshot of a tile and the tile deltas after the snapshot, in tick order.

Shown set
    The players in the visible set of one viewer, each with its band.

Limit
    The maximum number of players in a shown set. This document calls it K. By default, there is no
    limit.

Rank
    The position of a player in the list of the players in reach, nearest first. The viewer has its
    own ranks.

Band
    A rate of updates. A band sends the move of a player every n ticks.

Phase
    The offset of a player in the update interval. A hash of its id gives the phase.

Delta base
    The last position that a band sent for a player. A relative move starts from it.

Record table
    The bytes that the players produced in one tick, as numbered rows, and the row numbers of each
    player.

Pick
    The number of a row that one viewer gets. The picks of a viewer are in the order of the wire.

Spawn bundle
    The packets that make a subject appear on a client, in one bundle.

Profile entry
    The entry of a player in the player list of a client. The client needs it to show the player.

Edge
    One process of the Muxer. An edge holds a part of the connections.
```

---

# 2. The problem

The entity traffic of a world is:

```text
bytes per second = sum over viewers of (visible subjects × updates per second × bytes per update)
```

When players spread out, each visible set is small, and the total grows with N. When players
stand together, each viewer sees almost all other players, and the total grows with N². No
protocol removes this term. A client that shows N players must receive N players.

The Minecraft protocol adds four costs:

- The encryption keeps a stream state for each connection. Two connections never share
  encrypted bytes.
- The protocol has no packet for many entities. Each move is one packet of about 15 bytes.
- The reference server sends the latency of all N players to all N players at a fixed interval.
  It also sends the whole player list to each new player.
- The client shows a player only after it has the profile entry of that player.

The table gives estimates from a model of packet sizes, not measurements. The model assumes that
70% of the players move, a view distance of 10, a session of 30 minutes and K = 200.

| Case | Reference: per viewer / total | This design: per viewer / total |
|---|---|---|
| each viewer sees 50 players | 41.5 KB/s / 415 MB/s | 2.4 KB/s / 24 MB/s |
| each viewer sees 200 players | 71 KB/s / 714 MB/s | 9.5 KB/s / 95 MB/s |
| each viewer sees 1,000 players | 231 KB/s / 2.3 GB/s | 23 KB/s / 229 MB/s |
| all 10,000 players in one place | 1.9 MB/s / 19.3 GB/s | 32–51 KB/s / 315–512 MB/s |

Even with 50 visible players, the player list of the reference server costs about 30 KB/s for
each viewer. This traffic does not depend on the visible set.

Two limits do not change with any design:

- The downlink of one client. 1.9 MB/s is more than many home connections give.
- The draw cost on the client. The client draws each player that the server spawns. Near 1,000
  visible players, the frame rate of the client falls before the network fails.

Thus the server must limit the visible set.

---

# 4. Principles

1. The Muxer decides what each viewer receives. The tick never reads the Muxer.
2. The work of the Muxer in a tick is proportional to the changes and the subscriptions. It is
   not proportional to subjects × viewers.
3. The Muxer encodes the move of each player one time for each band that is due. All viewers that
   show the player in that band receive the same bytes.
4. Only the choice of the players, the picks, the copy of the picked rows, the encryption and the
   socket write occur once for each connection. The translation of a row to an older version occurs
   once for each version.
5. A limit and the bands bound the bytes for each viewer.
6. A subject that does not change costs zero bytes.
7. Entity replication has the policy `semantic` (sharding document, section 2). Each subject in
   the track radius reaches the viewer when the limit allows it. The update rate can differ from
   the reference. The limit, the bands, the impostors and time dilation are
   `intentional_deviation`.

---

# 5. Client behaviour that the design uses

Each line states a behaviour of the vanilla client. Each line is an assumption until a rule in
`docs/spec/` states it (`clean-room.md`). An implementation must not depend on an assumption
that has no rule.

| ID | Behaviour | Use in this design |
|---|---|---|
| C1 | The client ignores a move, data, motion, sync or remove packet for an entity id that it does not know. | None. A viewer receives only the records of its shown set and of the mobs that it holds. |
| C2 | The client does not create a player entity without the profile entry of that UUID. It logs a warning. | The host sends the profile entry before the spawn (section 7.5). For an unlisted player, the codec sends the profile-only entry in the same bundle, before the spawn. |
| C3 | The client draws a player whose profile entry is not listed. | An unlisted player has a profile-only entry that the client does not list. The host sends a full entry only for a listed player (section 7.5). |
| C4 | The player list shows a maximum of 80 entries. | None. The host sends the entry of each listed online player and the own entry of the receiver (section 7.5). |
| C5 | The client interpolates each move over a fixed number of client ticks. A path of steps with tick offsets keeps the motion continuous. With one step each 4 ticks, the subject does not stop. With one step each 10 ticks, it stops about half of the time. | The bands stay at 8 ticks or less, and each update is one linear move. |
| C6 | A relative move changes each axis by a maximum of about 8 blocks for each step. A larger change needs an absolute position sync. | The codec sends the absolute position when a delta overflows. |
| C7 | The client draws players up to some hundreds of blocks. Only the server decides which players a client shows. | The limit K is the only limit of the draw cost. |
| C8 | The client applies all packets of a bundle in one client tick. A bundle holds a maximum of 4,096 packets. | Spawn bundles are atomic. |
| C9 | A spawn with an id that the client knows replaces the entity. | A spawn bundle can repeat without a remove. |
| C10 | The client turns the head of an entity over a short fixed time. At a low rate, the head turns in jumps. | A slow band sends the head rotation only in its updates. |
| C11 | The ticking state packet changes the tick rate of the client. | Time dilation (section 7.9). This assumption has no confirmation. |
| C12 | The protocol compresses each packet alone. Packets below the threshold go without compression. | Compression gives nothing for moves. It matters for chunks. |

---

# 7. Design

## 7.1 The boundary

A cell does not build packets. At the end of a tick, a cell publishes one batch of tile deltas:

```rust
pub struct TileDeltas { pub tick: Tick, pub tiles: Vec<TileDelta> }                      // by TileKey
pub struct TileDelta { pub tile: TileKey, pub events: Vec<EntityEvent> } // by EntityId
pub enum EntityEvent { Spawn(..), Move(..), Data(..), Enter { from: TileKey }, Leave { to: TileKey }, Hide, Show, Respawn, Despawn, Effect(..) }
```

- The cell publishes only subjects that changed: a new transform, a spawn, a despawn, a move to
  another tile.
- One publisher path produces the events of mobs, items and falling blocks. A mob is a Bevy
  entity, so it has no row move and no separate mob path. The publisher derives the tile
  crossing of each entity from its position (`Assigned`, `PublishedTile` and `Departures` of
  `mcrs_minecraft_engine_entity_motion_replication`).
- `Hide` takes a subject out of the world that the viewers see, and `Show` puts it back. The cell
  decides which subjects are hidden: a player is hidden when a plugin gives it `Hidden<R>` or
  `HiddenBody<R>`, or when `Dying` states that its corpse is gone. The Muxer applies the decision,
  and the codec writes no record of a player whose body the Muxer marked as gone. A
  `Show` starts a new body, so its delta bases and its sent entries are those of its spawn bundle. A
  hidden player has no rank and does not count for the limit. The Muxer ignores `Hide` and `Show` for a subject that did not spawn. The cell still publishes
  its moves and its tile crossings, because a hidden player is also a viewer.
- `Respawn` starts a new body with the same id. The subject stays in each shown set. Each holder gets the
  removal and then the spawn bundle in the same tick. A signal or a swing before the
  `Respawn` belongs to the old body, and one after it belongs to the new body. Each goes only to the
  holders of its body. A hidden player has no body.
- One batch holds a maximum of one life of an id. An id does not despawn and spawn again in the
  same batch.
- The Muxer decides which viewer holds a subject. A `Despawn` does not change the holders in the
  codec. Each holder gets the loss from the Muxer, with the last signals of the subject before
  the removal.
- All other entity packets become events of the tile: equipment, animation, sound, passengers,
  damage. An entity packet outside the tile delta brings back the encode for each viewer.
- The tracker leaves the tick. `sync_entities`, `update_tracked_by` and their components go
  away. The shown sets and the watched tiles of the Muxer replace them.

## 7.2 Tiles and tile streams

A tile is a square of columns, 2 × 2 by default. The tile size is a parameter. The cell groups its
events by tile, and a viewer watches the tiles that a mob in range can stand in. The players of a
world are not kept by tile. One grid of cells of 4 blocks holds each player that is not hidden.

Each entity has one global `EntityId`. The wire
id of an entity comes from its `EntityId`. A player keeps the wire id of its session.

## 7.3 Encode once

The game supplies the codec:

```rust
pub trait ReplicationCodec: Send + 'static {
    fn write_news(&mut self, tick: u64, table: &mut CrowdTable);
    fn write_removal(&mut self, subject: EntityId, table: &mut CrowdTable);
    fn write_spawn(&mut self, subject: EntityId, table: &mut CrowdTable);
    fn hold(&mut self, viewer: ViewerId, change: Hold<'_>, out: &mut Vec<Bytes>); // mobs
    // ..
}
```

The record table lives for one tick. For each player that is not hidden, it holds these records:

- one update for each band that is due;
- the signals of the tick: swings, hurt, entity events;
- the changed entity data entries and attributes;
- the signals of a body that ended, one removal and one spawn bundle.

The codec writes each record one time. The Muxer asks for a removal or a spawn bundle only when a
viewer needs it.

Rules for the delta bases of a player:

- Each band has its own base. The codec writes the update of each due band, also when no viewer
  uses that band. Thus the bases of two bands are equal in each tick in which both are due.
- An update is one linear move from the base, or the absolute position when the move overflows
  (C6).
- After 100 ticks, the codec sends the absolute position again. It waits for a tick in which band 2
  is due. Then all bands are due, and all bands get the absolute position.
- A player at rest writes nothing when its three bases hold its last position.
- The spawn bundle carries the base of band 0. That base is at most 1 tick old.

The Muxer compresses each chunk version one time. All connections send the same compressed frame.

## 7.4 Interest: the nearest players and their bands

The Muxer keeps one shown set for each viewer. It is the only record of the players that the client
of the viewer holds. The crate `mcrs_engine_crowd` chooses the players, and it does not know
Minecraft.

A player is in reach at a horizontal distance of 128 blocks or less. A shown player stays in reach
for 8 more blocks. By default, the viewer shows each player in reach, and each player is in band 0.

An operator can turn on limits. The plugin of the edge takes `Option<Limits>`, and the default is
`None`. The type `Limits` has two values:

| Value | `Limits::default()` | Meaning |
|---|---|---|
| `shown` | 300 | the limit K of a shown set |
| `full_rate` | 128 | the count of players in reach up to which each player is in band 0 |

With limits, the count of players in reach matters. When at most `full_rate` players are in reach,
each shown player is in band 0. When more are in reach, the rank gives the band:

| Band | Rank | One move every | Updates per second |
|---|---|---|---|
| 0 | 0 to 31 | 2 ticks | 10 |
| 1 | 32 to 95 | 4 ticks | 5 |
| 2 | 96 and more | 8 ticks | 2.5 |

Rules for the plans, with and without limits:

- The Muxer plans one tenth of the viewers in each tick. A hash of the viewer gives its turn.
- The Muxer plans a viewer at once when it is new, when it respawned, or when it moved more than 8
  blocks since its last plan.
- When the product of the viewers and the players that are not hidden is at most 128 × 128, the Muxer
  plans each viewer in each tick with a change. Those plans are cheap, because both counts are small.
  The count of players alone does not bound the work: 5,000 viewers of 50 players make 5,000 plans.
- A plan does not run when no player and no viewpoint changed since the last plan.
- A viewer whose connection is behind gains no player.

Rules for the choice without limits:

- One plan gains each player in reach that the viewer does not show. A viewer whose connection was
  behind gets such a plan within 2 ticks after the connection is clear.
- A plan calculates no rank. It looks up each shown player in the grid. Then it visits the cells in
  reach.

Rules for the choice with limits:

- The distance of a rank includes the height. The id of the player breaks a tie.
- Each border of a rank has a hysteresis of one eighth of the border.
- A shown player stays shown until it leaves the reach and its margin, until it goes, or until the
  set is full and a nearer player needs its place. Its rank alone never drops it.
- The nearest part of a set is the first 0.4 × K ranks. A player of the nearest part must be shown.
  When the set is full, the farthest shown player gives its place to that player.
- When the set has free places, the nearest players that are not shown take them.
- A shown player with a rank of K or more has no exact rank. It gets the band of the rank after the
  last ranked player.
- A viewer fills its set after it joined, after it moved more than 8 blocks since its last plan, and
  after its reach changed. The state ends when a plan finds fewer players to add than it can gain. It
  does not start again when players leave the set.
- A viewer that fills its set gets a plan each 2 ticks.
- The first plan of a viewer gains at most 64 players. A later plan gains at most 8 players for each
  tick since the last plan while the viewer fills its set, and at most 2 after that. The nearest
  players come first.

After each plan of a viewer that is not behind, the nearest part is shown, up to the bound on the
gains of one plan. RFD 57 gives the reason for these rules and the measured churn.

Rules for the bands:

- A band is due for a player when `(tick + phase) mod n = 0`. The intervals 2, 4 and 8 are nested,
  so a slow band is due only in a tick in which each faster band is due.
- A player changes its band on the client in a tick in which both bands are due. The bases of the
  two bands are equal in that tick, so the change needs no absolute position.
- A new player starts in band 0, because its spawn bundle has the base of band 0. It changes to the
  band of its rank at the next tick in which both bands are due.

The Muxer writes the bytes of one viewer in this order:

1. the last signals of each body that ends;
2. the removals;
3. for each shown player that the viewer already held: its update, its signals, its changed entries;
4. the spawn bundles;
5. for each new player: its signals of the tick.

Steps 1, 2, 3 and 5 are picks: the Muxer appends row numbers to one list for all viewers, and it
copies no bytes. The spawn bundles are shared buffers. The output of a world in a tick is one batch,
the record table with the list of picks, and the ordered parts of each viewer. A part is a range of
the list or a list of shared buffers. The bridge translates the table and copies the rows (RFD 60,
"Batches of rows").

A player gets no update in the tick of its spawn. Signals and changed entries reach each viewer that
shows the player in the tick of the change, in each band.

A player that leaves, hides or changes its world goes out of the grid and out of each shown set in
the same tick. The Muxer has no index from a player to its viewers. When few bodies changed, it
looks for each of them in each set. When many changed, it walks each set one time.

A subject that is near a viewer can have a rank above 31 in a dense crowd. Its positions then
reach the viewer each 4 or 8 ticks. A reader of MVC-UNC-007 must use the positions that the band
of the viewer sent. No code reads them today.

The numbers come from a measurement of a crowd lobby. With 192 shown players at 2,500 players, the
server sent 382 Mbit/s. At 5,000 players, the Muxer of the older design took longer than a tick and
fell behind.

### Subjects with a tracking range

The limit and the bands apply only to players. A mob has the tracking range
of its type (`entity-tracking.md`, TRK-RNG-001). A viewer holds each mob within that range on X
and Z, and the codec sends each update of the mob to each viewer that holds it (TRK-UPD-009).
The Muxer keeps the mobs apart from the grid of the players, so a mob does not count for K.

The Muxer judges a mob again only in these cases:

- the mob spawns, despawns, or goes into another tile;
- the mob moves in a tile that is partly inside the range of the viewer;
- the viewer moves. Then the Muxer judges only the tiles that are partly inside the range.

A held mob stays held up to 1 block past its range, so a mob on the edge does not spawn and
despawn in each tick.

A slow client does not get a queue that grows. The host marks a connection as behind when more
than 512 KiB wait on its writer, and as clear again below 64 KiB. While a connection is behind,
the codec sends it no update of a mob and records the mob as missed. Spawn bundles, removals,
signals and columns still go. A viewer that is behind gains no player, but it loses players and
gets the updates of the players that it shows. When the connection is clear, the codec sends at most 1,024 missed
mobs in each tick: an absolute position at the base of the tracker, the velocity, the head yaw
and the entity data. Thus the client holds the state of every other viewer, and the next relative
move fits its base. A missed mob gets no relative move until its state goes.

The writer of a connection has two lanes. The ordered lane holds the columns, the teleports, the
keep-alives and every other packet in the order of the server. The deferred lane
holds the entity bytes of the Muxer in their own order, so a spawn stays before the updates of
its entity and a removal after them. The writer takes the deferred lane only when the ordered
lane is empty, in batches of 64 KiB, so a column waits behind little entity data. A respawn, a
login and a disconnect fence the lanes: the deferred bytes go before them. The writer
task ends a connection when the socket does not take one batch in 30 s. The bridge kicks a
connection when 256 MiB wait.

No limit applies to mobs. TRK-RNG-003 lets the limit stop only a pairing of a player.
In a pen of 50,000 pigs, the vanilla server pairs about 27,000 pigs with a viewer at the fence,
and the client must show the same set.

## 7.5 Profile entries and the player list

The rules of the player list are in `docs/spec/player-list.md`. The host owns one list for all
dimensions. The Muxer and the codec send no profile entry of a listed player and no list packet.

- Each client holds the profile entry of each listed player. The visible set and the dimension
  have no effect.
- The host encodes the name and the properties of a player one time, at its join. The packets of
  each later joiner use these bytes and the fields that change.
- The list for a joiner goes in more than one packet when its entries are larger than 512 KiB.
- The host sends the removal of an entry in the tick that the dimension removes the player. The
  removal goes after the packets that all dimensions made in that tick. It does not wait for the
  save of the player or for the Muxer. Thus `player_info_remove` and `remove_entities` have no
  fixed order.
- The engine sends no header and no footer of the list. A plugin can send them.

A player with at least one `Unlisted<R>` or `Hidden<R>` is an unlisted player (PLIST-UNL-001 to
PLIST-UNL-007). `R` is a type of the plugin, the reason. `HiddenBody<R>` does not change the list.
The component `HiddenBy` holds the set of reasons of a player. The set goes to the next dimension
as a whole, and the save does not hold it. A viewer with `Sees<R>` keeps the row of a player when it
sees each of its reasons. `docs/rfd/0075-tab-list-as-a-tree.md` states the rows.

- A dimension reports a change between listed and unlisted at the end of the tick, one time for each
  player that changed. The report of a login goes with the login. Thus the host sends no entry of
  a player that is unlisted from its first tick.
- The host applies the change before the packets of the same output. Thus the full entry comes
  before the first `player_chat`, and before the first spawn without a profile-only entry.
- The host sends the full entry, the game mode, the hat and the latency of an unlisted player only
  to its own client. The removal at the departure goes to all clients.
- The codec puts the profile-only entry in the spawn bundle, immediately before the `add_entity`.
  It keeps the encoded entry only while the player is unlisted. It keeps no record of the entries
  of a client, and it never sends a removal.

## 7.6 Chat and other broadcasts

- Signed player chat needs the profile entry of the sender at each recipient. Each recipient
  also has its own message index. Thus a signed chat to all players costs O(N²) bytes.
- Global chat goes out as system chat. Local chat in a radius stays signed when the sender is in
  the visible set of the recipient. This is `intentional_deviation`.
- Messages about a player that joins or leaves go to all players (PLIST-JOIN-001, PLIST-DEP-001).
- A broadcast with the same bytes for all players, such as the time, is encoded one time. Each
  edge gets one copy.

The implementation today has these limits:

- The server does not sign chat. A chat line of a player goes out as an unsigned `player_chat`,
  which needs the profile entry of the sender at the recipient. Each client has the entry of
  each listed player.
- A chat line of an unlisted player goes out as `disguised_chat`, which needs no
  profile entry.
- A change of dimension sends no join message and no leave message.

## 7.7 Spawn bundles

A player gets the full spawn bundle in each band: spawn, data, attributes, equipment, passengers.
The limit on the gains of a plan bounds the bytes of the bundles (section 7.4).

## 7.8 Edges

The Muxer runs as M processes, the edges. A load balancer gives each new connection to an edge.
The PROXY protocol v2 keeps the address of the client.

- Each edge subscribes to the union of the tiles that its viewers need.
- A cell sends each tile delta to each edge that subscribes: O(active tiles × M).
- An edge encodes O(changed players × bands) records, and translates them one time for each client
  version in use. It copies O(local viewers × K) records.
- No term is N². The density hits the limit K, not N.
- The Coordinator keeps the map from session to edge to owner cell. The edge sends the input of a
  player to the owner cell. The input applies at the start of the next tick of that cell.
- Random placement of connections makes each edge subscribe to almost all active tiles. This is
  acceptable up to about 32 edges. Above that, place connections by region or add relays.

Encryption runs on the edge, in the writer of each connection:

- CFB8 encrypts one block of AES for each byte, and each stream is serial. The throughput is
  50–300 MB/s for each core. This is an assumption. Measure it before use.
- At 500 MB/s of egress, the edges need about 2 to 10 cores for encryption. The reference
  traffic of 19.3 GB/s would need 64 to 400 cores.
- A possible gain: encrypt many connections at one time in wide AES instructions. Each stream
  stays serial, but the streams are independent. This is a hypothesis.

## 7.9 Density control

When 2,000 players or more stand in one place, the Muxer uses these controls in this order:

1. **The bands.** This control and the limit K are opt-in (section 7.4). Above `full_rate` players
   in reach, the ranks set the rates.
2. **The limit K.** The viewer shows only the nearest players.
3. **Impostors.** This control is optional and is `intentional_deviation`. One cheap entity for
   each tile shows the number of hidden players, for example a text display "+1,870". Its id comes
   from a reserved range. The Muxer encodes it one time.
4. **Time dilation.** This is the last guard. A cell ticks slower in wall time, and bytes per
   second fall with the tick rate. The logical tick does not use wall time, so the world stays
   deterministic.

Limits of time dilation:

- The Muxer tells the viewers of the cell the new tick rate (C11).
- The movement checks of the server must count logical ticks, not wall time.

## 7.10 Determinism and tests

- Tile deltas are a pure output of the tick. The world hash of
  `crates/vanilla/server/mcrs_minecraft_server/tests/it/tick_determinism.rs` includes them.
- The Muxer gives the tick only player input and tickets. Entity interest is not a ticket.
- The choice of a viewer is a pure function of the grid, the viewpoint, the limits and the shown set.
  Its bytes are a pure function of the record table and the shown set. A later step can split the
  viewers over threads.
- A client model decodes the bytes of a viewer with `mcrs_minecraft_client_world`. It checks
  these conditions:
  - the viewer never gets a spawn of its own id;
  - the profile entry of a player comes before its spawn;
  - the players on the client are equal to the shown set;
  - after a quiet interval, each shown player is at its position on the server.

## 7.11 Subjects that the client simulates

PHY-CMP-001 states that the client simulates items, falling blocks, primed TNT, arrows, thrown
items, llama spit, accelerated projectiles and experience orbs from the last state that the server
sent. It sets their position with no interpolation. A path of steps (C5) does not fit
them: between two steps the client runs its own simulation, and each step is a jump.

The rule for these categories follows `entity-tracking.md`, section 7.1:

- They use no path of steps and no band. An update sends the linear path: a relative move or
  `entity_position_sync` (TRK-UPD-003). It sends `set_entity_motion` only by TRK-UPD-007: when the
  type tracks velocity or the subject has the "needs sync" mark, and the velocity changed by a
  squared distance of more than `1.0E-7`.
- A tracker tick is an update at the update interval of the category, for a dirty entry, and for
  the "needs sync" mark of an impulse (TRK-UPD-001). A bounce on a block moves the counter, so
  that tracker tick is an update (TRK-UPD-011).
- A change of the position, a change of the on-ground flag and the precise mark of TRK-UPD-012
  only select the packet of an update. They do not make an update. A falling block and a primed
  TNT set the precise mark after a tick with a collision; an item uses the precision test of
  TRK-UPD-013.
- The spawn bundle is `add_entity` with the velocity, then `set_entity_data` with the entries that
  are not default. It has no `set_entity_motion` (TRK-UPD-015).
- A subject at rest sends nothing (TRK-UPD-016). This is the recorded deviation
  TRK-DEV-006: the reference sends a zero move at each 60th tracker tick. A field of items at rest
  thus costs zero bytes (principle 6).
- The codec never sends a position between two updates.

The cell decides which subjects changed. The motion pass of `physics-architecture.md` §6.3 lists in
`Movers` each subject with a new position, new collision flags, a bounce, or a new velocity after a
wake. `MotionPublish` turns each mover into a tile event with the position, the velocity, the
on-ground flag, the collision flags and the bounce. The tracker applies the rules above to these
events.

The codec of `mcrs_minecraft_replication` writes `on_ground: true` for every move today; the codec
for entities that are not players carries the real flag.

## 7.12 A parallel Muxer

When the Muxer thread is slower than the tick, the Muxer merges ticks:

- A step merges when the ends of 2 or more ticks wait in its queue. One waiting tick is the normal
  delay of the thread. The outputs of two waiting ticks leave the Muxer together, so the client
  cannot show them apart. When a step already applied a part of the oldest tick, that tick ends
  with its own output first.
- A merged step applies all calls up to the end of the newest waiting tick. Then it plans, encodes
  and sends one time. Thus the queue holds no complete tick from before the step.
- A viewer that leaves a world in a merged step gets no output of the merged ticks of that world.
  In a normal tick, it gets the output of its last tick.
- One merged output holds one update of each player and mob, as in one tick. An update is one move
  to the newest position, and an entry has its last value. Only signals and block changes add up.
- Signals stay in order. When a body has 8 signals that wait, a new signal replaces the oldest
  signal of the same kind. Thus a long merge can lose old swings, but never the last signal of a
  kind.
- No spawn, removal, view change or block change is lost. A block change goes only to the viewers
  that hold the column at the end of the step.
- The clock of the bands, the plans and the trackers counts outputs, not ticks. Merged ticks do not
  advance it. A clock of ticks starves a band when the merge is constant: with 2 ticks in each
  output, a player with an odd phase is never due.
- In an overload of N ticks for each output, the client sees each player at 1/N of the rate of its
  band. The refresh of the absolute position also comes N times later. The chunk rate of a viewer
  falls in the same way, because its budget grows one time for each output.

The Muxer runs on one thread. Its work in a tick has two parts:

- The codec writes the record table. The cost is proportional to the players that changed.
- For each viewer, the Muxer plans the shown set, walks it and picks the due rows. The cost is
  proportional to viewers × K.

The second part reads the grid and the table and writes the viewer and the list of picks. With one
list for each thread, no thread writes the data of another thread. Thus it can run on several
threads without a lock. The bytes of a viewer do not depend on the thread. No thread is added until
a measurement asks for it.

Tracker candidates come from a per-column list of the players within view (technique). The full
removal pass runs only when the change counter of that list moved. Tracking ranges follow the
category, capped by the view distance.

Encryption and the socket write run on the network threads, never on the Muxer or the tick.
CFB8 at ~125 MB/s per core (an assumption until measured): 24–95 MB/s of egress with spread
players needs 0.2–0.8 cores; 315–512 MB/s with all players in one crowd needs 2.5–4 cores. A
connection gets at most one flush per tick, and none when it has nothing to send (technique).

---

# 10. Sources

- Second Life, client cost of many avatars: https://community.secondlife.com/forums/topic/500570-the-era-of-150-avatars-in-a-region-is-here-we-have-a-performance-problem-viewer-side/
- Protocol packet formats: https://minecraft.wiki/w/Java_Edition_protocol/Packets
- Protocol encryption: https://minecraft.wiki/w/Java_Edition_protocol/Encryption
