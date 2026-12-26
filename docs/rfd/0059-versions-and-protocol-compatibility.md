# RFD 59: Versions and protocol compatibility

- Authors: andreypfau
- State: published
- Labels: architecture, protocol, network, crate
- Superseded in part by: RFD 65 (determination "One crate for each hop": the engine is the core and one
  engine crate, and no hop depends on another hop; Amendments 5 to 8 of RFD 65 replace the hop
  rules of this RFD)
- Amended by: RFD 85 (one route table for each client version, and the memory of a connection)

This RFD says how mcrs relates to versions of the game. It says which version the core follows,
which clients can join, how the network edge translates a frame of an older client, and how
content of one version is turned off. Read it before you change the wire layer, the network seams,
a translation crate, a registry or the way a data pack is loaded.

Two other RFDs hold parts of this design. RFD 60 gives the seams of the network layer that
translation uses. RFD 61 and RFD 62 give the interface of the translation rules.

The maintainer made the determination on 2026-12-15 and on 2026-12-16. Section "Determination"
lists each choice. The text marks each other choice as "proposed". Section "What is built" says
what exists in `main`, and section "What is not done" says what does not.

## Problem

`AGENTS.md` said that mcrs targets one snapshot and has "no backward compatibility and no
datafixer". A reader takes that to mean that a server on mcrs accepts only the client of that
snapshot. That conflicts with the mission in RFD 2. A proxy, a bot or a minigame server that uses
the crates has players on more than one version. It cannot use a library that refuses them.

The rule was written about saves and data, not about the protocol. Nothing wrote down the
difference. So an agent that designed the wire layer had no reason to leave room for a second
protocol version.

The first user with this need is a lobby behind a BungeeCord to Velocity forwarding chain, in
offline mode, with about 1500 players. Most of its players do not use the newest release.

## Direction

The maintainer gave this direction. It is the parent of the protocol design below.

The core follows the latest version of the game. Its registries, rules and data come from the
pinned client jar.

Content that a version added is a module. A server that does not add the module of a version runs
without that content.

A client of an older version can join a server whose core is newer. The protocol layer translates
for that client. When the server runs without the modules that the old client does not know, the
old client sees the complete world.

A data pack serves the server and not the client. So a server cuts its modules from the data pack
of the latest core, never from an old one.

## What is known

Each statement says how it is known.

- The client knows the numeric ids of blocks, block states, items and entity types. The ids change
  from one version to the next. Read in the data reports of each release.
- Registries that come from data are sent to the client in the configuration phase. Blocks and
  items are not among them. Read in public protocol documentation.
- Ids are not the only difference. Packet ids and field layouts change. So do the shapes of
  registry entries, tags, recipes, the types and shapes of data components on an item stack, the
  indices of entity metadata and the hashes of item stacks in a container click. Read in the
  reports and observed in the rules of the hop crates.
- A translator cannot sign a signed chat message again. Read in public protocol documentation.
- The client predicts its own movement with the rules of its own version. Assumption; not tested
  against two versions.
- An addition (a block, an item, a mob) turns off cleanly. A change of an existing mechanic does
  not turn off: the old form is a second set of rules for the same mechanic. The agent's analysis.

## Determination

The maintainer made each choice in this section. The options that were not chosen are in section
"Options not chosen".

**The version belongs to a connection.** The protocol version is a property of a connection, not
of a world. A detail of the wire that differs between versions lives only in the protocol and
translation crates. A game system does not depend on it.

**The native typed packets are the model of the server** (2026-12-15). The engine and the plugins
send native typed packets or native frames. They never see a packet id or a structure of another
version. No packet model that is independent of the version exists.

**Translation converts frames at the network edge** (2026-12-15). It runs in the network seams of
RFD 60, not in the tick. This answers the open question of the first draft, which asked where a
packet is translated.

**Plugins do not know versions** (2026-12-15). The engine and the plugins see no protocol number
and no capability query. No send returns an error that depends on the version. Each outbound
packet has a rule for each supported version, and a test checks it.

**The error policy is liveness where it is safe** (2026-12-15). Section "Errors" gives the
outcomes.

**The native target follows snapshots** (2026-12-15). `main` and production follow the pinned
snapshot. A translated route keeps the stable releases.

**Ids are generated, rules are written by hand** (2026-12-15). The ids and the packet tables of
each release come from the data reports of its jar. The update tool writes them. The rules that
change a field are hand-written Rust, one hop at a time. The byte layouts of a schema are constant
Rust tables.

**The supported range** (2026-12-16, extended 2026-12-23). Clients of protocol 769 (release 1.21.4)
to the native protocol 778 (26.4). The first range started at protocol 771.

**One crate for each hop** (2026-12-16). The translation engine is one crate. Each hop between two
adjacent protocols is one crate. A user takes the hops from the native protocol down to its oldest
version, and does not compile the rules of the rest.

**Movement of an old client.** The server moves each player by the rules of the core. When those
rules differ from the rules of the client's version, the server corrects the player. The movement
rules are a public point.

**Content that an old client does not know.** By default, a server accepts a version only when each
loaded module exists in it. The table that maps ids for a version is a public point.

**Saves.** The core keeps one save format, and a `DataVersion` mismatch stays a loud error. A
converter for an older save is a separate offline tool. The load path of the server never contains
it.

**The registries and tags are prepared once for each version** (2026-12-23). The registries do not
change after the start, so each client of one version gets the same bytes. The server translates
them once for each version, not once for each join. The native form is ready at the start. The form
of an older version is made at the first join of that version, because many versions are supported
and some are never used. Each form stays until the server stops.

**Disconnect texts** (2026-12-15). A close uses a translatable key of the game where one exists. It
uses a short English text for a case of its own. The text for an unsupported version names the
supported range.

## What is built

### The path of a frame

1. At the handshake, the listener asks its selector for the transform of the client protocol. An
   unknown protocol gets the refusal text with the supported range.
2. Inbound, the reader task decompresses a frame and gives it to the transform. The transform
   returns zero or more native frames. The switch rules, the phase and the movement check see only
   native frames.
3. Outbound, a writer appends a native packet to the writer queue. Stage 1 of the transform runs at
   the append and writes the records of the client protocol.
4. A broadcast encodes a shared packet once. The transform can give a client form for the packet.
   One connection then translates and frames it. Each connection with the same form and
   compression threshold reuses the frame. RFD 60 gives the life of a frame. A connection that
   gets no form translates the packet for itself. Section "A broadcast on translated
   connections" says which packets have a form.
5. Stage 2 runs in the writer task, where the frames have their final order. It holds the rules
   that read state of the session in wire order.
6. A close sends a disconnect body. The transform takes the native body and renumbers only its
   packet id through the hops, in the configuration and play phases. A close in the login phase
   and a failed renumber send the native body. No rule
   runs at a close, and the transform does not use the close class.

A native connection uses the variant `Native` of the transform. Its frames pass unchanged.

### The prepared configuration

`PreparedConfiguration` of the top crate holds the native packets of the registries and the tags, and
their translation for each version. It holds them as finished frames for the compression threshold of
the server, so a join compresses none of them. It takes encoded packets, so the crate does not depend
on the registries.

`ConfigurationStatePlugin` owns the resource `RegistryRecords`. It makes the resource from
`CurrentRegistries` when the plugin finishes. The plugin that loads the registries must finish before it.
If the registries are absent at that moment, the server stops before the first tick.

It frames each native packet when the plugin finishes. If a packet does not fit in a frame, the server
stops before the first tick, so it writes no world. The check does not cover the packets of an older
version. If a translated packet does not fit, the entry keeps it as a record. The writer then closes each
client of that version with the cause `OverBudget`.

1. The native records have two forms: with all data, and with the entries of the known packs by
   reference. The answer of the client to the known packs selects the form. The first hop empties the
   answer of a translated client. So a translated client gets all data, which the translation reads.
2. The entry of an older version comes from stage 1 of the transform. A copy of the
   first session that joins translates each native packet, so the settings of the server apply.
   All sessions of one server have the same settings.

   A background task translates and compresses the packets, because this work takes several milliseconds
   and must not lengthen a tick. The clients of that version wait in the step
   `ConfigurationStep::Registries` until the task ends. The task then wakes the pass between two ticks.
   The entry keeps the parts and the state of that copy. If the task panics, the server logs the version,
   and the entry is a failed translation.
3. A join calls `RawConnection::append_prepared`. The queue copy gets a copy of the facts and the hop
   states. The queue gets an ordered list of `PreparedPart` with no copy of the bytes. A packet with an
   id that is not negative is one frame, except in the cases of point 5. Each other record stays a
   record, so the writer copy reads the facts in their order. The connection then sends the facts of the
   reader copy.
4. A failed translation is kept as the entry, with its counters. Each client of that version is
   closed with that error, and its session reports those counters.
5. The translation crate chooses which packet is a frame. The writer copy does not see a frame, so a
   packet that changes the phase must not become one. A packet that leaves the configuration phase, and
   each packet after it, stays a record. A packet that does not fit in a frame also stays a record.
6. The queue gives its compression threshold to `install`. A session with another threshold gets the
   records, and its writer compresses them.

The entry is correct only for a session that starts as the session of point 2 did. So a session gets the
entry only when its registry facts and its hop states have the default values. Another session translates
the native records itself, also in the tick.

Two cases exist: a plugin sent a registry before the known packs answer, or
a host sends the registries again in a second configuration phase. `ConfigurationStatePlugin` refuses the
acknowledgement of a second configuration phase, so only another host reaches the second case.

A hop can thus keep a fact of the registries in its own state (RFD 65, Amendment 8). A test compares the
records and the session for each case with the translation of each packet, on each compiled route.
The sessions of these cases and of another threshold are translated in the tick.

A connection that does not use `append_prepared` translates each packet as before. A proxy needs this
path, because it gets the registries from another server.

### A broadcast on translated connections

A broadcast is translated and compressed once for each client version. The scope of such a
result is the version, not the session. A connection has a form only in the play phase, after its
registry facts are published.

A packet has the scope of the version when each hop of its route meets these conditions:

- The hop does not claim the packet for the writer copy.
- The hop has no hook on the play phase as a whole.
- The hop has a hook that reads only the packet, or it has no hook and only renumbers the id.

The session follows the reconfiguration, login, respawn, add entity and remove entities packets.
These packets never have this scope, except the last two for the records of players, as stated
below. A hook reads the session unless its
row declares that it reads only the packet. The row names each further packet id that the hook
writes, so the route checks that id at the next hop. A new hook without a declaration is thus
safe.

The form of such a packet is the protocol of the client. The form of the chunk packet also holds
the level facts that its translation reads. A frame is shared only when the output is one packet,
or when all packets of a run have one id. `Subjects::Introduced`, below, is the exception.

A hop can claim a packet only to know the entity that the packet names. Hop 772 must find each
mannequin, and hop 773 must know each angry mob. The state of these entities is in the writer copy,
so the thread that shares a result cannot read it. The producer of the records states the subjects
instead. `Subjects::Players` says that each entity of the records is a player.
`Subjects::Any` makes no statement.

A hop has two lists of packets with session state. `session` names the packets that always need it.
`entities` names the packets that need it only to know the entity. For `Subjects::Players` the route
does not apply `entities`, each rule gets the player type, and no copy keeps the type of the entity.
A producer that states `Players` for a spawn thus states it for each later record of that player.
Hop 769 drops the entity data of an entity whose type it does not know.
A player bundle opens and closes in the same records, so the bundle state of a hop does not change.

`Subjects::Introduced` says that the records add each entity that they are about. The queue copy then
keeps the types of the last four added entities, and translates the block for the version. It writes
one internal record for each added entity, and the writer copy of each session reads it. A route with a
hop that keeps more than the type treats such a block as `Subjects::Any`. RFD 83 gives the reason.

A player has an odd entity id and each other entity has an even one. Thus a player never has the id
of an entity that a session tracks, also when an id is used again.

The translated blocks of the replication are shared in the same way, for one dispatch. A block is
shared when the queue copy translates no packet of it with session state. A block has the subjects
`Players` when it holds the whole bundles of players, and `Any` in each other case.

The loss counters stay exact. The cache keeps the change of the counters with each shared result.
Each connection that reuses the result adds that change to its own counters.

### Crates

| Crate | Layer | Content |
|---|---|---|
| `mcrs_minecraft_protocol` | 2 | `EndpointProfile`, a closed static table with one row for each admitted protocol (769, 770, 771, 772, 773, 774, 775, 776, 777 and the native one); the traits `FrameTransform` and `TransformSelector`; `Identity` |
| `mcrs_minecraft_network`, `mcrs_minecraft_network_server` | 3 | the reader task, the writer queue and the writer task, generic over the transform; the listener, generic over the selector (RFD 60) |
| `mcrs_minecraft_protocol_translation_core` | 4 | schema identity, id remaps, plans, the record sink and its budget, the session state, the editor of RFD 62, the error type |
| `mcrs_minecraft_protocol_translation_rules` | 4 | the engine: the walks over stacks, texts, chunks, commands, particles and entity data, and the dispatch skeleton of a hop |
| `mcrs_minecraft_protocol_translation_777` | 4 | the hop 778 to 777 |
| `mcrs_minecraft_protocol_translation_776` | 4 | the hop 777 to 776 |
| `mcrs_minecraft_protocol_translation_775` | 4 | the hop 776 to 775 |
| `mcrs_minecraft_protocol_translation_774` | 4 | the hop 775 to 774 |
| `mcrs_minecraft_protocol_translation_773` | 4 | the hop 774 to 773 |
| `mcrs_minecraft_protocol_translation_772` | 4 | the hop 773 to 772 |
| `mcrs_minecraft_protocol_translation_771` | 4 | the hop 772 to 771 |
| `mcrs_minecraft_protocol_translation_770` | 4 | the hop 771 to 770 |
| `mcrs_minecraft_protocol_translation_769` | 4 | the hop 770 to 769 |
| `mcrs_minecraft_protocol_translation` | 4 | the enum `Hop` with one variant for each compiled hop, one state field for each compiled hop, `Transform`, `Selector` and the chain that runs the hops in order |
| `mcrs_minecraft_protocol_layout` | 4 | the byte layouts of the schemas 772 and 778 as constant tables, and a walker that checks a body against a layout |
| `mcrs_minecraft_engine_connection`, `mcrs_minecraft_engine_server` | 5 | the server connection and the server plugin take a `Selector` |

A hop crate depends on the core and on the engine crate `mcrs_minecraft_protocol_translation_rules`.
It never depends on another hop crate. A hop is a static table of rows and hooks, and the engine
runs the skeleton (RFD 65, Amendment 7). The state that one hop reads belongs to that hop (RFD 65,
Amendment 8). No translation crate depends on
Bevy or tokio, and none depends directly on the registries. One hop crate uses a crate of play
packet data: `mcrs_minecraft_protocol_translation_776` uses the shared field types of
`mcrs_minecraft_protocol_field`. Through that crate, the registries reach each build with the hop
776. The tests of 777 use the registries and the typed clientbound packets as dev-dependencies.

The features do not change the rows of `EndpointProfile`. A new hop adds its row to the wire crate.

The traits live in layer 2, and layer 3 uses them as generic parameters. The top crate in layer 4
implements them. So no layer depends on a layer above it.

The data that the hops share lives in the crates that own the concept. The historical item shape
tables live in `mcrs_minecraft_item_shape`. The wire codec of a paletted container lives in
`mcrs_minecraft_chunk`.

### Features

The top crate has the features `oldest-777` to `oldest-769`, one for each hop. Each feature adds
its hop and the hops above it. The same features exist on `mcrs_minecraft_engine_connection`, on
`mcrs_minecraft_engine_server` and at the root of the workspace. The root default is `oldest-769`,
so a client of each protocol from 769 (1.21.4) to 778 joins.
Without a feature, `Hop` has no variant and only native clients join.

A feature leaves out only the rules of a hop. The core always holds the packet ids of the schemas
769 to 778 and the id remaps of all releases.

A hop whose rules are not all written is not in the default build: its feature
`oldest-<protocol>` is off. A hop in a default feature is complete, and the generator fails when
it is not (RFD 65, Amendment 6). No server setting and no runtime flag admits an incomplete route.

### Data

- `assets/mcrs/protocol_translation/<protocol>/` holds the reports of each release from 769 to 778.
- `assets/mcrs/protocol_translation/manifest/` holds the hand-written manifest of each hop. It has
  one row for each packet in each state and direction, with its translation class, outcome, rule
  and tests.
  It also holds the item component defaults, the shape deltas and the substitutes.
- `assets/mcrs/protocol_translation/remap.bin` holds the generated id remaps.
- `cargo run -p mcrs_minecraft_update -- translation` writes the reports of each protocol.
  `cargo run -p mcrs_minecraft_translation_generator` writes the remaps.
- `docs/spec/translation-769.md` to `docs/spec/translation-777.md` state the rules of each built hop.
  `docs/spec/translation-claims.md` states the claims that all hops share.

### Checks

- A test over the manifests checks that each packet name of both schemas of a hop has one row, that
  no outbound row is unsupported, and that each implemented row names a test.
- A test with a counting allocator checks that a warm chain translates without an allocation.
- The tests of 776, 775, the core, the layout crate and the top crate replay recorded captures
  (`.cap` fixtures) through the chain or through the layout walker. The hop 777 has no capture
  test.

## Facts between the copies of a transform

This section amends section "The path of a frame".

### The three copies

The connection clones the transform of the handshake three times. Each copy has its own session
state, and no copy reads the state of another copy.

| Copy | Owner | Method | Input |
|---|---|---|---|
| Queue copy | the connection, in the application | `outbound` | each native clientbound packet, at the append |
| Writer copy | the writer task | `frame` | each record of the queue, in wire order |
| Reader copy | the reader task | `inbound` | each serverbound frame of the client |

A fact is a value that a rule writes in one copy and that a rule reads in another copy. The reading
copy holds the default value of the fact, and the rule gives a wrong result. These facts exist
today:

| Fact | Hop | Written in | Read in | Result today |
|---|---|---|---|---|
| holder ids of the default patches | 775 | queue, `registry_data` | writer, container slots and entity data | a `music_disc_bounce` in a container has no `jukebox_playable`, so the client plays the song 13 |
| id of the session clock | 774 | queue, `registry_data` | writer, `set_time` | the clock with the id 0 sets the day time; the key order of the server hides it |
| keys of three synchronized registries | 774 | queue, `registry_data` | reader, `set_creative_mode_slot` | a holder by key is malformed, and the session closes |
| game mode "spectator" | 774 | queue, `login`, `respawn`, `game_event` | reader, `interact` | correct: the fact is `SessionState::spectator` |
| last teleport | 776 | queue, `player_position` | reader, `accept_teleportation` and `move_player_pos_rot` | correct: the fact is `SessionState::teleport`. A newer teleport can replace it between the two packets, so each read compares the id |

The tests of `mcrs_minecraft_protocol_translation` drive three clones of one transform as the
connection does. They show each result of the table.

### What the copies share

The tables of a route depend only on the version of the client. `Selector` bakes one `RouteTable`
for each compiled hop: the remaps, the packet plans, the scopes of the play packets, the packet ids
that change the phase or the level, and the plans of RFD 85. Each session
of that version holds the same `Baked<RouteTable>`. A copy of the table for each session costs 55 KB
for each player of 1.21.4.

The registry facts of a prepared configuration are the same for each session of the version. The
session holds each of them as a `Baked` value. A rule that writes a fact takes its own copy first
(`Baked::own`), so a session with other registries does not change the facts of another session.

### What each copy sees

The writer copy sees each record that the queue copy writes, in each phase. `FrameWriter` gives
each record of a part with records, and each shared packet, to `frame`. A part with a frame of the
shared cache skips `frame`. That is correct because `session_down` leaves a record with an id that
is not negative unchanged. The one exception is the end of a level, and a shared packet is not one.
A record is in the client form. Only a record that a hop claims is in the native form, with a mark.

So the writer copy sees no form between two hops. Hop 774 removes the registry
`minecraft:world_clock`, so the writer copy never sees it, and it cannot derive the clock id.
The holder ids of hop 775 are positions in the registry of the 775 form. The writer copy sees the
registry of the oldest form. On the route to 775 that is the same registry. On the route to 774 the
position of `minecraft:bounce` is the same in the recorded session, but no rule of hop 774 states
that it keeps the keys and their order. A rule of hop 775 that reads the registry of a lower hop
depends on that unstated invariant. This design does not take that dependency. The clock id needs
the fact record in any case, so the holder ids use the same record.

The reader copy sees only serverbound frames. No serverbound packet holds a registry or the game
mode, so the reader copy cannot derive its facts either.

### Rule 1: from the queue copy to the writer copy

- **Self-derivation first.** When a fact is in a packet that the writer copy translates, a rule in
  the writer copy reads it there. A fact of this section does not cross.
- **Otherwise a fact record.** The queue copy sends the fact in the record stream. The record
  stream is the only path from the queue to the writer task, so the fact keeps the order of the
  records and adds no channel.
- **Owner of the value.** The core crate holds the facts for the writer copy as one value type in
  the session state, with a version. A rule writes a fact through a method of the session state.
  That method adds 1 to the version, with wrapping.
- **Write.** `chain::down` keeps the version before it runs the hops. When the version changes, the
  chain appends one fact record after the records of the hops. The record id is `i32::MIN`. The body
  is the value, encoded by the core with the codec of `mcrs_minecraft_protocol`.
- **Unchanged packet.** When the hops leave the packet unchanged but the version changes, the chain
  writes the input packet as a record, then the fact record, and returns `Written`.
- **No hop sees the record.** The chain writes the record after the last hop. So no hop gets it in
  `step`, and the hold of hop 777 with `Records::raw` never holds it.
- **Id.** A mark of a claim is `-1 - id`. Only the source id `i32::MAX` gives `i32::MIN`, and no table
  has that id. `chain::down` returns `Internal` for that source id.
- **Read.** `chain::session_down` decodes a fact record into the session state of the writer copy.
  It returns `Written` with no record. A body that does not decode is `Internal`.
- **Rate.** The chain writes one fact record after each packet that changes a fact. The facts of
  the table change only at a `registry_data` packet of the configuration phase. That is a few
  records for each configuration.

The fact record never reaches the socket:

1. `FrameWriter::append` encodes the records that `FrameTransform::frame` writes. For a fact
   record, `FrameTransform::frame` writes no record. `session_down` returns `Unchanged` only for an id that is not negative, so the
   writer never encodes the input record.
2. A part with a frame of the shared cache or of the prepared configuration holds one packet with an id
   that is not negative. A
   translated output with a fact record has two records, so it gets no frame. The writer task does
   not call `FrameTransform::frame` for such a part, and `session_down` would leave the packet
   unchanged.
3. A close encodes only the native disconnect body, renumbered by `disconnect`. No record goes
   through the close path. The writer task frames each batch only through `FrameWriter::frame`, and it
   drops the batches that are left after a stop.
4. A broadcast packet goes through `translate_shared` of a connection, unless the connection
   reuses a frame. A connection has a form only when its facts are published, so a reused frame
   holds no fact. A fact record stays in the translated records of one connection, and that
   connection appends them to its own queue. `append_shared` queues the native packet only when
   the translation left it unchanged.
5. A fact that a deferred record changes reaches the writer copy at the next fence, in order with
   that record.

`append_records` and `append_deferred` count the records that they append. The fact record adds
one to that count. The only reader of the count is the packet telemetry of the engine bridge, so
this design accepts the difference.

### Rule 2: from the queue copy to the reader copy

- **Path.** The fact moves on the switch channel of the reader, which is the only path from the
  connection to the reader task. The connection holds its sender: `inbound_switch` before
  `finish_login`, then `play_switch`. The queue copy is in the same connection.
- **Value.** The facts for the reader copy are the registry keys in `RegistryFacts`, and the spectator
  mode and the last teleport in `SessionState`. Each has its own version. When a version changes, the
  core makes one `ReaderFacts`. Each fact is an optional field of that value, and only a changed
  fact is present. Thus a teleport does not send the registry keys again. The registry keys are a
  `Baked` value, so all sessions of one version read one copy.
- **Trait change.** `FrameTransform` gets the type `InboundFact` and two methods with default bodies:
  - `take_inbound_fact(&mut self) -> Option<Self::InboundFact>`. The queue copy returns the facts
    when their version changed since the last call. The default returns `None`.
  - `apply_inbound_fact(&mut self, fact: Self::InboundFact)`. The reader copy moves the facts into
    its session state. The default does nothing.

  `Identity` has the fact `()`. It and the variant `Native` keep the default methods.
- **Send.** After each call that runs `outbound`, the connection calls `take_inbound_fact`. It sends
  the result as a new `InboundSwitch` variant on the sender that it holds.
- **Apply.** The reader task applies each switch before it decodes the next frame. For a fact, it
  calls `apply_inbound_fact`.

Order guarantee: the connection sends the fact at the append of the packet that changes it. The
writer frames that packet later. So the reader has the fact before each frame that the client sends
after it receives the packet. A fact can arrive early, but never late. A frame that the client sends
before it receives the packet can get the new fact. Results:

- **Registry keys.** The client sends `set_creative_mode_slot` only in the play phase, after it
  receives `finish_configuration`. The facts come before that packet, so no frame sees old keys.
- **Teleport.** An accept of an older teleport can see the newer one. The rule compares the id, so
  it does not use the destination of another teleport. The hop then writes the accept of the older id
  with the values of the client, and the server ignores it.
- **Game mode.** An attack that the client sends between the append and the receipt of the new game
  mode is translated with the new game mode. A server of 1.21.11 uses its own game mode when it
  handles the attack, so the result is the same.

### Rule 3: no other direction

- **From the reader copy.** No path goes from the reader task to the queue or to the writer task,
  except through the application. A rule that needs such a fact gets a form in one copy. Examples are
  the clock of hop 773 and the dialog and the rotation of hop 772.
- **From the writer copy to the reader copy.** The writer task holds no sender of the switch channel.
  This design does not add one.
- **Precondition of the 773 clock.** A form of the 773 clock in the writer copy uses the game time of
  each `set_time`. CMD-TIME-009 says that the server sends `set_time` every 20 ticks. The mcrs server
  does not send it at that rate yet.

### The end of a level

`SessionState::passage` reads one packet of the target schema and names its effect on the session:

- **A phase.** The packet changes the phase only, or it changes nothing.
- **A level.** The packet is `login`, or it is a `respawn` to another level.
- **The end of the game.** The packet moves the phase from the game phase to the configuration phase.

The queue copy, the writer copy and the reader copy call `passage` for each frame. Each copy then
calls `pass` with the result, so the state of the three copies ends at the same packets.

- **Level end.** At a level and at the end of the game, the writer copy also calls `level_end` of each
  hop. Hop 772 removes the list entry of each NPC. Hop 773 forgets the angers.
- **Order.** The records of `level_end` go to the socket before the trigger packet. When `level_end`
  writes a record, the chain writes the trigger packet after it and returns `Written`. Otherwise the
  chain returns `Unchanged`, and the writer encodes the trigger packet. An error removes the records
  of the call.
- **Entity types.** `SessionState::pass` clears the entity types at a level and at the end of the
  game. A `respawn` in the same level keeps them. The server can omit the entity removals at a
  dimension change, because the client drops the entities at `respawn` (DIM-CHG-007).
- **State of a hop.** At the end of the game, `Session::pass` calls `leave_game` of the state of each
  hop. Each field of such a state ends there or in `level_end`. The next configuration can send
  other registries and other world clocks.
  A hop whose state is the default holds no memory (RFD 85).

### Rank

1. **Registry keys of hop 774.** Must be fixed. A valid creative action closes the session.
2. **Holder ids of hop 775.** Must be fixed. The defect is in the default build. It gives a wrong
   song with no error and no counter.
3. **Clock id of hop 774.** It goes in the fact record of rule 1, at no added cost.
4. **Game mode of hop 774.** It goes in the reader facts of rule 2. An attack of a spectator behind a
   vanilla server of 26.x then translates to `spectator_action`.

### Options not chosen

- **Shared session state behind a lock.** The ownership rules of `CLAUDE.md` forbid `Arc`, `Mutex`
  and atomics as shared state.
- **A claim of `registry_data`.** The claim moves the configuration state into the writer copy. The
  queue copy then loses the facts that it reads in `explode`, `level_particles` and the cursor.
- **Facts from the settings at creation.** The hop would read the data pack of the server, and a
  proxy does not know it.
- **Derivation in the writer copy from the client form.** It ties a rule of one hop to the forms of
  the lower hops, and the writer copy never sees the world clocks.
- **No claim of `set_time` by hop 774.** It fixes the clock id. The 773 clock needs `set_time` in the
  writer copy.
- **A pruned component for an unknown key.** No session closes, but the stack loses the component.
  It changes TR774-SB-003.
- **A second channel from the queue to the writer.** The record stream already orders the facts.
  Each boundary has one mechanism.
- **A typed fact as an associated type of `FrameTransform`.** The switch type would become generic,
  and rule 1 needs bytes in any case. One codec serves both rules.

## Errors

`TranslateError` is a small `Copy` enum: `Malformed`, `Unsupported`, `MissingMapping`, `Budget`,
`InvalidState` and `Internal`. Each case ends in one of three outcomes. None is a silent drop.

- A listed and counted degradation or emulation, as a row of the manifest states.
- An inbound resync, for example a claim that never matches, so that the server sends the slot
  again.
- A closed session, with a disconnect text first where the phase has a disconnect packet.

Inbound, malformed bytes from the client close that session with a text. Outbound, a value that a
rule cannot translate is an invariant failure. The queue does not append the frame for that
recipient, and that session closes with the internal text. The other sessions stay open.

The send that fails returns `SendError::Ended` with the reason `EndReason::Transform` to its
caller. Each later send on that connection returns the same error. A send after any other end
returns the same error type, so the error does not depend on the version.

## What is not done

- **Protocols below 769.** The hops 777 to 769 exist, and the root default compiles all of them.
  Protocols below 769 stay out of scope.
- **Open questions of the hops.** The section "Unresolved" of a hop specification lists the
  experiments that are not done. These are TQ-02, TQ-05, TQ-07, TQ-08 and TQ-09 of
  `translation-772.md`, TQ-05 of `translation-773.md` and TQ-09 of `translation-777.md`. The
  code follows the rule of each item as the specification states it today.
- **A periodic time packet.** CMD-TIME-009 lists a `set_time` with no entries each 20 ticks. The
  mcrs server does not send it. It sends `set_time` only when a clock changes, at the end of a
  pause, at a join and at a departure. So no hop rule can rely on that cadence.
- **Content modules.** No module of content exists, and the core loads all content of the native
  version.
- **The id table as a public point**, and the refusal of a version for an unknown module.
- **The movement rules as a public point.** The server moves each player by the rules of the core
  only.
- **A status response for the protocol of the client.** The status response always states the
  native protocol. So an old client marks the server as incompatible in its list, but it can join.
- **Disconnect bodies for each phase and close class.** Today a close renumbers the packet id of
  the native body and keeps the body.
- **The offline save converter.**
- **Proxy directions.** The rules translate clientbound packets down and serverbound packets up. A
  proxy with an older backend needs the two other directions. Some of them keep state.
- **The proxy product, the edge core, Bedrock and a direct encoder** for the older forms.
- **The pages of the site.** `concepts/one-version.mdx` still says that the translator has no
  code.

## Migration

The work landed in this order. Each step kept the native client working.

1. Build: generated sources marked, each crate checked with its own features.
2. Data: the chunk codec moved into `mcrs_minecraft_chunk`, the item shape tables, the translation
   assets and the update steps.
3. Network: `EndpointProfile` replaced the old login version type. The network crates became
   generic over the transform, with an interim selector that admitted 777 without a transform.
4. The hop 777, the core and the top crate. `Selector` replaced the interim selector, and the same
   change deleted the interim selector.
5. The hops 776 and 775, and the root default `oldest-775`.
6. The field editor of RFD 62, then the hops 774, 773 and 772, one crate each.
7. The root default `oldest-772`.
8. The hop 772 to 771 and the root default `oldest-771`.
9. The hops 771 to 770 and 770 to 769, and the root default `oldest-769`.

## Options not chosen

- **A copy of the core for each version.** Each fix would be made several times, and the crates
  would stop being one library.
- **A wire layer that follows the oldest client.** Each new feature would wait for a translation,
  and the core would keep the oldest model.
- **A packet model independent of the version.** Each hop would decode and encode each packet in
  full. Translation converts only the fields that change.
- **A schema compiler of a third party.** The compilers that were read decode each whole packet into
  owned values on each hop, and need a schema corpus that we would write.
- **Typed packets encoded once for each version.** Each game system would need a form for each
  version, and the engine would know versions.
- **Translation in the tick.** It is serial on the tick and needs a mark for a translated frame. The
  section "The prepared configuration" states when a configuration is translated in the tick.
- **The prepared configuration in the cache of shared frames.** A reused frame does not install the
  facts and the hop states in the queue copy.
- **A cache of translated packets by their content.** It hashes each packet of each join to find a
  result that is known from the version. It needs a lock between the connections. It also lists by
  hand what each hop reads and changes, and a new hop makes that list wrong without a compile error.
- **Each version prepared at the start.** The start then pays for versions that no client uses.
- **A refusal at the sender with a typed error.** A producer cannot act on an error that depends
  on the version. Superseded on 2026-12-15 by "plugins do not know versions".
- **One crate with every version.** A user would compile all hops. Replaced on 2026-12-16 by one
  crate for each hop.
- **A substitute for each unknown block for each client by default.** A substitute with another
  collision shape breaks the prediction of the client.
- **A datafixer in the core.**

## What would reopen this

- A measurement that shows that the translation of one connection costs more than its writer task
  can give.
- A version whose changes cannot be expressed as modules and data.
- A user who needs one old version and none of the newer content. That favours a wire crate for
  that version over translation.
- A proxy that becomes the main product, with a range that grows to many versions. Then a model
  that is independent of the version can pay, in a proxy crate.
- A transition whose layout differences are too many for hand-written rules.

## Objections

- The Bedrock protocol is a second protocol in the repository. This RFD does not say whether
  Bedrock uses the same translator. It stands.
- A signed chat message cannot be translated. An old client and a new client on one server see
  chat that is not signed for one of them. It stands until the chat design answers it.
- An invariant failure on a shared frame closes each recipient of that schema in the same pass.
  The controls are the manifest test, the hop tests and the captures. It stands.
- The engine plugins take the concrete `Selector` of the top crate, not a generic
  `TransformSelector`. A user with its own transform uses the network crates without the engine
  plugins. It stands until a second transform exists.
- Total coverage makes each new native packet more expensive: it needs a row in each hop before it
  merges. An identity or renumber row covers most hops without a rule. It stands.

## References

- RFD 2: Mission, principles and values.
- RFD 30: Item components as shapes, with no closed sum of value types.
- RFD 51: Crate boundaries by capability.
- RFD 60: Network seams for protocol translation.
- RFD 61: One pass-through cursor for the translation rules.
- RFD 62: Field edits for the translation rules.
- Issue #537: one implemented version, and the network edge translates client protocols.
- Issue #412: one targeted version at a time, with no backward compatibility.
- This RFD was drafted as RFD 4 in pull request #1145.

## Status

2026-12-20: a note of RFD 62, Amendment 3. The rules that two or more hops share leave the core for
a new crate, `mcrs_minecraft_protocol_translation_rules`. The determination "One crate for each
hop" keeps its direction: the engine is now two crates, and each hop is one crate. The row of the
core in the table "Crates" loses the shared rules of the hops. The new row is:

| Crate | Layer | Content |
|---|---|---|
| `mcrs_minecraft_protocol_translation_rules` | 4 | the rules that two or more hops share: text and hover walks, key substitutes, block state rules, saved entry names, chunk sections, hashed claims and tag joins |

The top crate with no hop feature takes the core without this crate.

2026-12-20: RFD 65 supersedes the engine part of the determination "One crate for each hop". Each
hop is still one crate. The engine is now the core and two crates,
`mcrs_minecraft_protocol_translation_stack` and `mcrs_minecraft_protocol_translation_rules`. No
hop depends on another hop. The paragraph after the table "Crates", which lets a hop use the rules
of a newer hop, ends when step 3 of RFD 65 is built.

2026-12-20: Amendments 5 to 8 of RFD 65 replace the hop rules of this RFD. The engine is the core and
one crate, `mcrs_minecraft_protocol_translation_rules`; the crate `mcrs_minecraft_protocol_translation_stack`
goes. A hop is a static table, and the engine owns the skeleton. The state that one hop reads leaves
the shared session state. The server setting `incomplete_translation` goes, and the feature of a hop
is the only gate.

2026-12-23: The cache of shared frames also serves translated connections. A transform gives the
client form of a shared packet. RFD 60 gives the life of a frame. This amends point 4 of
"The path of a frame" and points 2 and 4 of "The fact record never reaches the socket".

2026-12-24: The prepared configuration holds finished frames, and a background task makes the entry
of an older version. This amends "The prepared configuration" and point 2 of "The fact record never
reaches the socket".

2026-12-25: A translated connection has a form for each packet with the scope of the version, not
only for the chunk packet. Section "A broadcast on translated connections" gives the rules.
