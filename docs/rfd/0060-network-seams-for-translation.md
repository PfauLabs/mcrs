# RFD 60: Network seams for protocol translation

- Authors: andreypfau
- State: published
- Labels: network, protocol, crate

This RFD gives the network part of RFD 59. It says where a frame of a translated connection passes
the network layer, how a connection chooses its protocol, and how a connection ends. It also gives
the target API of a network session, of which only the first part is built. Read it before you
change the handshake, the reader task, the writer queue, the writer task or the close path of a
connection.

The maintainer made the determination on 2026-12-15. Section "Determination" lists each choice.
The text marks each other choice as "proposed".

## Problem

Translation must pass each frame of a connection through one seam for each direction. Before this
work, the network layer had these defects:

- A clientbound writer reached the queue through several methods. A seam had to cover each method.
- The rules that switch the phase after a packet, and the movement check, read native packet ids
  in the reader. Translation must run before them.
- The order of appends was not the order on the wire. A deferred lane merged at the pop. A rule
  that keeps state must run where the final order exists.
- The version was a closed type with two rows, and a table of packet counts for each row.
- The end of a connection lost its reason. The reader logged and stopped. The writer set a flag.
  The bridge counted a dead socket as an overflow kick.
- Some ends sent no text, and the writer dropped a packet that it could not frame.
- The login ran only as Bevy observers, so a proxy or a test could not log a client in without
  Bevy.

## Determination

The maintainer made each choice in this section.

- **The target API is accepted in full** (2026-12-15). It has four parts: the endpoint profile, one
  send handle, one inbound and one outbound seam, and a login machine without I/O that the engine
  drives at the tick. A proxy and a test use the same login.
- **Malformed wire data gives a disconnect with a text** (2026-12-15). Overload gives a kick,
  never a drop. A full inbound queue is not an overload: it holds the peer back. Section "Inbound
  queue" gives the reason.
- **Plugins do not know versions** (2026-12-15), as RFD 59 says. No send returns an error that
  depends on the version.
- **The network API can break** (2026-12-15). A cleaner and simpler API is welcome when it adds no
  complexity. The target comes by steps of migration, not by a rewrite beside the old stack.
- **The disconnect texts use translatable keys of the game where they exist** (2026-12-15).

The agent proposed that stage 2 runs in the writer task. The maintainer merged that design in pull
request #1316.

## What is built

### Endpoint profile

`EndpointProfile` in `mcrs_minecraft_protocol` (layer 2) has one row for each admitted protocol.
A row holds the protocol number, the first and the last release name, the switch mode of the
configuration phase, the key form of the login, and the ids of the two packets that start and
finish the configuration. The release names come from a generated file. The rows are 769 to 777
and the native protocol. `EndpointProfile::NATIVE` is the native row. The table is closed and
static: the features of the translation crates do not change it, and a new hop adds its row here.

### Frame transform

The frame module of `mcrs_minecraft_protocol` holds two traits.

- `FrameTransform` converts the frames of one connection. `inbound` converts one source frame into
  zero or more native frames. `outbound` converts one native packet into records at the append
  (stage 1). `frame` converts a packet in the writer task (stage 2). `connection_packet` converts a
  packet that the connection writes on its own, a close or a keep-alive, for a phase. The
  translating transform renumbers only the packet id of the native body. `shared_form` takes the
  id of a packet and gives the client form of that packet, or none. A form says that the output of `outbound`, and of
  `frame` for that output, depends only on the packet and the form. `tally_since` and `add_tally`
  keep the counters of a session that reuses the output. `outbound` and `shares_records` take the
  `Subjects` of the records, and `subjects` gives those of an encoded block (RFD 59, "A broadcast on
  translated connections").
- `TransformSelector` gives the transform for an endpoint profile, or none. `oldest` gives the
  oldest profile that it admits. The refusal text uses it to name the supported range.

`Identity` is the transform that changes nothing. The translating implementation is in layer 4
(RFD 59).

### Seams

- **Inbound.** The reader task reads, decrypts, splits and decompresses a frame. Then the transform
  runs. The switch rules, the inbound phase and the movement check see native frames only.
- **Outbound, stage 1.** Each writer appends to the writer queue. Stage 1 runs at the append.
- **Shared frames.** A broadcast encodes a frame once. The cache of shared frames holds one frame
  for each form and compression threshold of a packet. A packet with no form takes the path of its
  own connection.

  The sender states the life of a packet in the payload. The frames of a `Dispatch` packet stay
  while its sender holds the packet and repeats it (see "The life of a shared frame"). The
  frames of a `Held` packet stay as long as another owner holds the packet. Only the column packets,
  the command trees and the introductions of RFD 83 are `Held`. The bridge states the life of an
  introduction, because it keeps the run. A `Held` packet owns its whole buffer, because
  another slice of the buffer counts as an owner. The bridge removes all frames when no connection
  is left.

  The cache makes a frame for each form and threshold that two or more recipients want. It also
  makes a frame of a column for one recipient. All other packets go unframed to the writer task.
  "Compression on the background pool" says where a frame is made. Superseded on 2026-12-27: a
  dispatch framed at most 512 KiB of packets for translated forms and for forms with one recipient.
  That limit is gone, because the tick no longer pays for the compression.

  Between two ticks, no dispatch starts after the deadline of the next tick, except the one that
  each pass does first. Thus such work delays a tick by one dispatch at most.

  When a packet has an error that each recipient of the form meets, the cache keeps the reason of
  the end. A frame task that stops without a result is such an error for each form of that task. A
  form of the same packet in another task does not fail. The append ends the
  session with this reason and returns the end as an error. The bridge counts the failure. Then it
  drops the planned packets of that queue and counts them as undelivered. When only the
  translation for all recipients is not possible, the packet goes unframed to its connection, and
  the transform of that connection translates it.

  A login or a respawn can change the form of the packets behind it. Such a packet is a barrier of
  the plan. The visit phase plans a queue up to the barrier, and the write phase stops behind it.
  The same dispatch then does its four phases again for the queues that stopped there. The packets
  behind a barrier thus get their forms from the new level. Superseded on 2026-12-27: the visit
  phase planned the full queue, and the write phase stopped before a column that had no form.

  A packet with a head for each connection shares a body only when its form needs no translation.
  Each other connection translates the packet itself.
  RFD 59, "A broadcast on translated connections", says which results connections share.

- **Dispatch.** A dispatch has four phases. The visit phase, the row phase and the write phase use
  the compute pool.
  1. The visit phase counts the recipients of each form. Each lane has its own counts, and the main
     thread adds them to the cache.
  2. The row phase translates the record tables of the crowds, one time for each version. The
     lanes share the rows of one table. See "Batches of rows".
  3. The frame phase runs on the main thread. It makes the small frames, and it starts a background
     task for the others. The main thread borrows the transform of a recipient for a small
     translated frame and returns it at once. A background task gets a clone of that transform.
  4. The write phase appends the queues of the connections. It reads the cache and does not change
     it. A packet without a form or a second recipient
     goes unframed to the writer task. A queue stops at a packet whose frame is
     not made yet.

  Superseded on 2026-12-27: the frame phase made all frames of the dispatch on the compute pool. The
  first 16 recipients of the forms lent their transforms in turn. The main thread waited for the
  slowest frame, and the compression was thus work of the tick.

  The main thread splits the listed connections into contiguous parts of equal work, one for each
  lane. A lane has its own buffers, telemetry and list of writer tasks to wake. The main thread adds
  these in the order of the lanes. It ends connections in the order of the list, after the lanes of
  a round. Thus the result does not depend on the number of threads. A round has 1024 connections.
  When the list is longer, a round has 8192 connections, because the main thread waits for the
  slowest lane of each round. The slots of a round are on the stack, and a slot has 64 bytes.
  All steps of a dispatch use the same lanes. At the end of a tick, the lanes, the row
  parts and the frame jobs release spare room by the scratch rule of RFD 84. The buffers of a
  translation follow this rule too.

  A lane holds the translated blocks of the replication until the end of the dispatch. The key is
  the address of the buffer. The codec thus gives the same buffer to all viewers that gain one
  subject. When a block has viewers in many lanes, each lane translates it once for each form. The
  number of lanes is thus the limit of the repeated work. A native viewer needs no translation.

  Small work stays on the main thread, because the start of pool threads costs 20 to 50
  microseconds. The pool starts when each lane gets 256 units of work or more. One unit is
  approximately 0.125 microseconds. A visit is two units. The visit phase counts the units of the
  write phase for each connection:

  - one for the connection, and one for each queue entry;
  - one for each block of a native connection, and one for each 16 picked rows;
  - for each packet that the connection translates itself, four units plus one for each 64 bytes.

  The last item applies to each packet in a block of a translated connection, and to a packet with
  no form. It also applies to a picked row of a session that does not share records. These weights
  come from a profile with 5000 players: a spawn bundle costs 6 microseconds, and a translated row
  costs 0.5 microseconds. The count does not know that a lane already holds a block, so a block
  that many viewers share has too many units.

  A connection that waits for a shared frame counts one unit, because its write only looks for the
  frame.

  The dispatch of a tick visits only these connections:

  - a connection with packets in its queue. A write that empties the queue is not a reason for a visit;
  - a connection that waits for a shared frame, when the task of that frame ended. Such a connection
    gets no visit for its queue before that end;
  - a connection whose last dispatch left unsent bytes or found an end;
  - a connection that is not in play, or that enters play;
  - one twentieth of all connections in each tick, by the entity index.

  The last group finds an end that the writer task reports while the queue is empty. Such an end is a
  timeout or a stalled socket, and the bridge sees it 20 ticks later at most. The reader task reports
  a peer that closed, and the bridge sees that end in the same tick.

- **Prepared frames.** `append_prepared` queues a list of `PreparedPart`: a finished frame or records.
  Each frame is one part, because the frame hook reads one frame at a time. RFD 59, "The prepared
  configuration", states who makes them.
- **Outbound, stage 2.** The writer of a connection frames the packets in their wire order. Stage 2
  runs there, off the tick. The writer runs in its network task, or in a job of the background pool
  for a large batch.

### Compression on the background pool

Status on 2026-12-27: built.

The dimension tick compresses nothing. The main thread compresses nothing when it has a background
pool. The background pool is the one pool of RFD 71, section 7. Three kinds of work go to it.

| Work | Goes to the background pool | Stays |
|---|---|---|
| Columns | all columns that the Muxer gets, in batches | nothing |
| Shared frames | a column, a player chat message, a packet of 16 KiB or more, and each packet that the threshold compresses | other frames, on the main thread |
| Batch of one connection | a batch with 16 KiB of work or more | smaller batches, in the network task |

A small job stays, because the hop to the pool has a cost of its own. A measurement gives the limit.
In it, 2000 players join in 5 s. The value is the processor time of the server in the first 9 s, as
the median of 4 alternate runs.

| Limit | Processor time |
|---|---|
| no pool | 5.77 s |
| 4 KiB | 5.95 s |
| 16 KiB | 5.79 s |
| 64 KiB | 5.78 s |

With 4 KiB, the hop to the pool costs more than the work that it moves. 16 KiB is the smallest
measured limit without that cost. On an Apple M4 Max, the deflate does about 480 MB/s and the cipher
about 105 MB/s. At these speeds, the work below the limit holds a socket thread for about 0.03 ms.
With a cipher, the time is about 0.16 ms.

**Columns.** The dimension sends the encoded packet of a column. The Muxer opens the version of the
column at once, so the log keeps each change from that moment. The Muxer divides the columns of a
tick evenly between the threads of the pool. A task has 4 to 16 columns, because each task makes its
own compressor. Fewer than 4 columns are one task. The Muxer sends the columns of a tick when all
tasks of that tick end. At the next send or departure, it sends the columns that are ready and does
not wait for the others. Entity packets, block changes and departures never wait for a column. A
block change during the compression goes to the log, and a player gets it one time, after the column.

**Shared frames.** The main thread divides the packets of a dispatch between the threads of the
pool. A task of less than 16 KiB takes a further packet, because the start of a task costs more than
its work.

All forms of one packet are in one task, so the task unpacks a column one time. A task clones
the transform of one recipient for each translated form. The connection thus stays free. The clone
does not hold the list of the tracked entities, because no hook of a shared frame reads that list.
A task drops the translated content of a form when the frame of that form is ready. When a
translation of a small packet makes an output that the threshold compresses, the frame moves to a
task. The translated output and its tally go with it, so the task translates nothing again.

**Batch of one connection.** The work of a batch is the bytes of the packets that the threshold
compresses. With a cipher, all bytes of the batch are work, frames that are already made included.
The writer goes with the batch to the job. The job runs stage 2, the compression, the frame hook and
the cipher, and gives the writer back. The engine supplies the function that starts a job. Without a
pool, the function gives the job back, and the writer frames the batch in its network task.

#### The order and the waits

- A queue stops at the first packet whose frame is in work. The packets behind it stay in the queue,
  and a disconnect also stays. The queues of other connections go on.
- The end of a frame task wakes the main loop. The next dispatch visits only the connections that
  wait for a frame of that task.
- A connection has one framing job at a time. Its writer waits for the job before it takes the next
  batch. No network thread waits.
- The main thread never waits for a background task. It waits only for the lanes of the compute pool.
- The wait for the pool is not a stalled socket, because the peer did not cause it.

#### The failures

- **The compression of a column fails.** The stream has no version. The Muxer asks the dimension
  again only after a change of the column, because an equal column fails again. When a change arrived
  during the compression, the Muxer asks at once. A task that ends without a result has the same
  effect and writes an error to the log. A column that gets a first player again also causes one
  request. The players that wait for the column continue to wait.
- **A result is late.** A result fills only the version that it was made for. The Muxer drops the
  result of a version that is gone.
- **A shared frame fails, or its task ends without a result.** The session of each recipient ends
  with the reason, as "Shared frames" says.
- **A framing job ends without a result.** The connection of that job ends with an internal reason,
  because the job had its writer. Other connections do not change.
- **A connection closes during its job.** The writer has 30 s for its last packets, the disconnect
  text included. After that time, the result of the job is dropped.

#### The memory of a queue that waits

A queue counts the bytes of its entries from the frame to its end. The visit phase
states the bytes of an entry one time, and the entry keeps the number. When these bytes and the unsent bytes of
the connection are larger than 256 MiB, the bridge ends the connection. This is the limit of a slow
socket. When the peer left, the queue goes.

A cached entry stays while its frame is in work. The batches of rows that the queue names also stay.

#### Without a background pool

Each kind of work also runs without the pool. The Muxer compresses the columns at once, the main
thread makes all frames, and the network task frames each batch. The Muxer also compresses at once
when it runs inline.

### The life of a shared frame

The cache finds a packet by the address and the length of its buffer. An entry holds the buffer, so
that no other packet can get the same address.

A sender can hold a packet and send it again. An example is the map of a lobby, which goes to each
new player. The cache keeps the frames of such a packet:

- An entry ends when only the cache holds its buffer.
- An entry of a packet that the sender did not declare as held also ends after 1200 ticks
  without a use, which is one minute. A dispatch between two ticks does not count.
- The cache does not keep a packet of less than 1024 bytes that had one recipient for each form,
  unless the sender declared it as held. Its frame costs less than its entry.
- A frame with one recipient goes at the end of the dispatch in which the recipient took it.
- An entry with a frame in work does not end.
- A dispatch examines at most 64 kept entries. The cost of the check does not grow with the cache.

### Equal packets

A plugin can encode the same packet for each player apart. The buffers are then different, and the
cache does not find the first one. `bridge_outbound` compares the bytes of the `OwnEntityState`
packets of one run, because these packets arrive encoded. It replaces an equal packet with the first one. It does not compare a packet of more than 8 KiB,
because the comparison reads each byte. The table is empty at the start of each run.

A run of packets that introduces its own entities is compared with the kept runs, without the limit of
8 KiB. These runs stay between two calls. Their limit is 4 MiB. When they are larger at the end of a
call, the bridge keeps only the runs of that call. RFD 83, "The frames of an introduction are shared",
states the rule.

### Batches of rows

The Muxer gives the bridge one batch for each world in a tick. A batch holds the rows of the record
table and one list of row numbers for all viewers. The queue entry of a viewer has the number of
the batch and a range of that list. The entry thus copies no row.

The bridge owns the batches in `PendingConnections`. When no connection waits for a
shared frame at the end of a dispatch, it releases all batches. Otherwise, only the dispatch of the
tick releases each batch that no queue names. A batch can thus stay for one more tick. A queue that
waits for a shared frame can name a batch for more than one dispatch. The translated rows of that batch also stay. Superseded on 2026-12-27: the bridge released
all batches at the end of the dispatch that follows `bridge_outbound`.

When no connection is left, the bridge releases the batches with the shared frames. An entry
without its batch writes nothing, and the bridge counts it as undelivered.

The row phase translates a table one time for each version when both conditions hold:

- the sessions of that version share records, as for a shared frame;
- the viewers of that version pick at least as many rows as the table has.

The phase cuts the rows of a version into parts, and each part has a contiguous range of each table.
A transform has one user at a time. Thus each part borrows the transform of a different connection
of the version, and a version has at most 16 parts. The lanes translate the parts of all versions
together. Then the bridge appends the parts in the order of the rows, one task for each version. The
result is the same as for one part. The bridge starts one lane for each 64 rows, and fewer than 128
rows stay on the main thread.

The phase keeps the change of the session counters for each row. A session that copies the row adds the same change. A table has few
different changes, so a viewer counts its rows for each change and adds each change one time.

The rows describe players only, so the bridge translates them with `Subjects::Players`.

A row stays with its connection when a hook of the version reads the session. The write phase then
translates that row with the transform of the connection, in the order of the picks. The same
applies to a session that does not share records.

The write phase copies the picked rows into one buffer of the size of these rows. The buffer goes to
the queue of the connection. Adjacent rows are one copy. A native viewer copies from the table of the
Muxer. When the transform of the connection translates the rows, the size before the translation is
the first size of the buffer.

### Runs of broadcasts

A burst of joins costs the main thread the fan-out of each broadcast to each recipient. Thus the
bridge puts adjacent messages of one kind with the same recipients into one run. A run is one
queue entry and one shared block of records. A kind is one variant of the payload.

A run needs a broadcast to all players or to one dimension, with two or more recipients. It takes
only adjacent messages, so the order does not change. It takes no more messages after its records
reach 64 KiB.

These kinds never travel in a run:

- a disconnect, which ends the queue of a connection;
- a column, a command tree and a player list packet, which arrive encoded;
- the replication and the state of the own entity, which also arrive encoded;
- a player chat message, which has a head for each connection.

### Frame hook

Some proxies use their own layout of a compressed frame toward a server. `Upstream` of
`mcrs_minecraft_network_server` describes a proxy by its IP address. It can hold a `FrameHook`, a
`fn` pointer that lays out each compressed frame for that proxy. FRAME-012 of
`docs/spec/compression.md` states the result.

- The hook runs in the writer of the connection, after compression and before the cipher. The shared
  frames and the tick do not know it.
- The hook places the zlib stream and does not get a buffer to copy it to. A shared frame thus stays
  one allocation for all recipients. With a cipher, each connection has its own copy, as before.
- `into_raw_connection` takes the hook. `PacketIo` does not hold it, because the packets that
  `PacketIo` sends itself do not go through the writer task.
- The writer holds the hook as an optional value and checks it once for each frame. The check is
  small next to the cipher and the socket.
- mcrs holds no layout of a named proxy.

These options were not chosen:

- A header function in the encoder and in the key of the shared frames. The tick then runs it.
- A generic parameter of the connection. It reaches the engine.
- A type parameter of the writer. It saves the check, but each function of the writer task then
  carries it for one function pointer.
- A chain of `dyn` handlers. A handler can break the framing.

### Inbound queue

- The queue between the reader task and the tick is the only queue of unread packets. It has a
  limit of packets and a limit of bytes for each connection.
- The reader task waits when the queue is full. TCP then holds the peer back. The server does not
  drop a packet and does not end the connection.
- The bridge does not read the queue while the player joins a dimension. This state ends without a
  packet of the peer. In each other state the bridge reads the queue, because the next packet can
  change that state.
- The reason: a full queue shows that the server is slow or that the player still joins. The peer
  did nothing wrong, so a kick punishes the wrong side. The packet rate limit ends a flood.
- A second queue behind this one was tried. It had no limit during the join, and it ended the
  connection with no text after the join.

### Lifetime of a column version

Status on 2026-12-23: built.

The edge holds one version of a column for each dimension. The version is the column packet and the
log of the changes after it. RFD 84, section 7, gives the form in which the edge holds the packet. The frames of the packet live as long as the edge holds the packet.

A column stream lives while a player holds the column or waits for it. A version that no player
waits for is a kept version. A later player gets the packet and then the logged changes.

The age of a version counts from its publication. A use does not make it younger. The edge checks
the age and the size once in each tick, before it sends the columns. It removes a kept version in
these cases:

- It is 600 ticks (30 seconds) old.
- All versions of the edge, with their logs, are larger than 64 MiB. The edge removes the oldest
  publication first.
- Its log needs more than 32 changes.

The edge does not remove a version that a player waits for because of its age or its size. An old
version goes at the first check after the last player took it. A waited version has a limit of 256 changes. Over
that limit, the edge asks the dimension for a new version. A removed version sends no request. The
next player who needs the column causes one.

Each `ColumnChange` names its audience:

- `Everyone`: the holders of the column get the change, and the log keeps it.
- `Holders`: only the holders get the change. An event has this audience. It can skip one player,
  and it can name a block. Then only the holders within 64 blocks of that block get the event.
- `Newcomers`: only the log keeps the change.

`ColumnAudience` holds this rule. The edge and the tests ask it who gets a change.

At the end of each block step, the log holds each block write of that step. The holders get a write
with the client flag at the next broadcast. A write that no broadcast of the step sent goes to the
log as `Newcomers` in the same step. These are a write without the client flag, a write of the block
events and a write in a pause. Without this rule, a player who takes the column before the next
broadcast gets an old block.

The data of a block entity follows the change of its block. The block step sends
`block_entity_data` after the block packet of the section, to the same audience. It sends the data
only for a type that has an update packet. A step that replaces the block with another block sends
no data, because the block entity of the old block still exists in that step. The log counts the
size of the data.

The edge gives each column stream a subscription id. A request for a version carries the id, and
the version returns it. The edge drops a version with another id. Such a version comes from a
stream that ended, and it misses the changes between the two streams.

A new version can hold other light than the clients that hold the column. The dimension then sends
the light of the version to the holders.

The 64 MiB limit and the limit of a column batch count the column packets and the logged changes.
They do not count the frames. Superseded in part by RFD 84, section 7: the 64 MiB limit counts the
form that the edge holds, and the limit of a batch counts the unpacked packet. A column that waits
for its compression counts with its unpacked packet.

When a column does not encode, the dimension keeps it as unavailable. It tries again when the
column enters the loaded area again, or when a player needs the column after all players left it.
"Compression on the background pool" says what the edge does when the compression fails.

### End of a connection

- The reader task, stage 1 at the append and the writer task each report an end as an
  `EndReason`: the peer closed, an I/O error, a malformed frame, a budget, a transform fault, a
  timeout, an unexpected keep-alive, a stalled socket, or an internal end. The first reason wins.
- `ServerSideConnection::close` ends a connection on its end reason, and counts it as a lost socket
  or an ended session. The login loop and both directions of the bridge call it. A send after the
  end returns `SendError::Ended` with the reason.
- `DisconnectTexts` of `mcrs_minecraft_network_server` holds the text of a protocol close, of an
  internal close and of a timeout. An unexpected keep-alive gets the text of a timeout. A stalled
  socket gets no text, because it takes no bytes. A close after the acknowledgement of the login sends the text of the
  configuration phase.
- The bridge sends a broadcast only to connections in play.

The release of an ended connection is not work of the tick. A mass leave otherwise frees each send
queue, translation session and inbound queue on the main thread.

- The end of a connection moves the connection to its writer task. The writer task delivers the
  queued packets, the disconnect packet included, and frees the state.
- The writer task gives the last packets 30 s. After that time, it drops them.
- When the writer task cannot take the connection, the caller frees it. This occurs on wasm,
  which has no such hand-over, and when the writer task is gone.
- When the reader task reports a lost socket, the bridge encodes and translates nothing more for
  that connection. It drops the queue and counts the packets as undelivered. A queued disconnect
  still ends the connection with its cause.

### Listener and login

- `mcrs_minecraft_network_server` is generic over the selector: the intent, the listener, the
  accept loop and WebTransport.
- `join` of `mcrs_minecraft_network` logs in by the endpoint profile.

### Crates

No crate is new. The changes are in these crates:

- layer 2: `mcrs_minecraft_protocol`;
- layer 3: `mcrs_minecraft_network` and `mcrs_minecraft_network_server`;
- layer 5, group `engine/core`: `mcrs_minecraft_engine_packet_events`;
- layer 5, group `engine/host`: `mcrs_minecraft_engine_connection`, `mcrs_minecraft_engine_login`
  and `mcrs_minecraft_engine_bridge`;
- layer 5, group `engine/client`: `mcrs_minecraft_client_connection`.

## What is not done

These parts of the target API are decided and not built. Each one deletes the old path in the pull
request that moves its last caller.

- **One send handle.** One type is the only way to send. It replaces the send methods of the raw
  connection and its switch methods. Control is one method, and the kick limits move into it.
- **A bounded control channel.** It replaces the unbounded channel that carries the switches to the
  reader.
- **A login machine without I/O.** A state machine in `mcrs_minecraft_network_server`, with its
  limits as a setting of the server plugin. The engine drives it at the tick, and a proxy drives it
  without Bevy. It replaces the login observers of `mcrs_minecraft_engine_login`.
- **The phase from the session.** The ECS component of the connection state derives from the
  inbound phase of the session. The rate limit of packets moves into the session.
- **A plugin frame bound to native packets**, and a typed play custom payload. The payload variants
  of the engine bus that carry encoded bytes go away.
- **Disconnect bodies built before the close**, one for each phase and close class.

One task for each connection is proposed and conditional. It needs a measurement against two tasks
first.

## Options not chosen

- **A new network stack beside the old one, then a switch.** It breaks "one way to do one thing"
  and the limit of open migrations.
- **Stage 2 at the hand-over on the ECS side.** It is serial on the tick and needs a mark for a
  translated frame.
- **Login as an async function in the accept task.** The timeout of the login counts ticks, and the
  engine would need a callback for admission.
- **A trait for the login policy.** It has one implementation, so RFD 51 gives it no reason.
- **A drop of a frame on overload or on an oversize frame.** It breaks "kick, never drop".
- **A disconnect text that the rules make at the close.** A failed rule would make the text. Today
  the close only renumbers the packet id. The target builds the bodies before the close.

## What would reopen this

- A rule that needs a fact from the other direction faster than a bounded channel gives it.
- A switch that must arm at the socket write and not at the append.
- A login specification that stops counting the timeout in ticks.
- A proxy that comes before the lobby. Then the login machine is on the critical path.

## Objections

- The login machine and its two drivers can be more code than the observers. It stands until the
  login step shows the count of lines.
- The reader, the writer queue and the writer task each hold a copy of the transform, so a
  translated connection has three copies of the session state. It is answered: RFD 59, "Facts
  between the copies of a transform", gives the paths for a fact.
- A broadcast to many translated connections runs the rules once for each connection, and loses
  the cache of shared frames, for each packet with no form. A packet that reads the session has
  no form. It stands until the lobby measures the cost, as RFD 59 says in "What would reopen
  this".
- Three trackers of the phase can disagree. Each derives from the same packets, and the login
  transcripts test the agreement. It stands.

## References

- RFD 50: The crates of the online login and the table of login packets.
- RFD 51: Crate boundaries by capability.
- RFD 53: Network crates by capability.
- RFD 59: Versions and protocol compatibility.
- Issue #538: translate between the targeted protocol and 26.3 at the network edge.
- Issue #1111: a server accept path without Bevy.
- Issue #296: the proxy library.

## Status

2026-12-25: adds the runs of broadcasts, the batches of rows, the release of an ended connection and
the phases of a dispatch. Corrects the rows of `EndpointProfile` and two objections that the code no
longer matches. Adds the life of a shared frame and the equal packets.

2026-12-27: adds "Compression on the background pool". The compression leaves the tick and the
dispatch. The limit of 512 KiB for each dispatch and the frame phase on the compute pool are
superseded. A login or a respawn is a barrier of the plan of a queue. A frame task that stops
without a result fails only its own forms. The age of a shared frame counts ticks. A frame task has
at least 16 KiB of packets when the dispatch has so many.
