---
paths:
  - "crates/**/mcrs_engine_*/**"
  - "crates/**/mcrs_minecraft_engine*/**"
  - "crates/rules/world/mcrs_minecraft_random_tick/**"
  - "crates/rules/world/mcrs_minecraft_simulation/**"
  - "crates/rules/world/mcrs_minecraft_simulation_queue/**"
  - "crates/rules/physics/**"
  - "crates/rules/mob/mcrs_minecraft_mob_ai/**"
  - "crates/vanilla/world/mcrs_minecraft_vanilla_mob_goals/**"
  - "crates/vanilla/world/mcrs_minecraft_vanilla_mobs/**"
  - "crates/vanilla/player/**"
  - "crates/rules/mob/mcrs_minecraft_goals/**"
  - "crates/rules/mob/mcrs_minecraft_mob_control/**"
  - "crates/rules/mob/mcrs_minecraft_mob_view/**"
  - "crates/engine/entity/mcrs_minecraft_replication/**"
  - "crates/engine/entity/mcrs_minecraft_replication_codec/**"
  - "crates/rules/world/mcrs_minecraft_light_engine/**"
  - "crates/vanilla/world/mcrs_minecraft_vanilla_light/**"
  - "crates/rules/entity/mcrs_minecraft_move_predict/**"
  - "crates/network/mcrs_minecraft_move_validate/**"
  - "crates/vanilla/server/mcrs_minecraft_server/**"
---

# Simulation: determinism and dimensions

## Dimension sub-apps

`WorldClocks` reaches dimension systems as a field of `DimInput`.

## Determinism

`docs/minecraft-bevy-sharding-architecture.md` is the one home of the compatibility levels
(section 2) and of determinism (section 18). Simulation schedules are tested with ambiguity
detection set to error.

## Order of the systems

These rules apply to the engine and to each plugin. RFD 58, "What a phase queues", lists the sync
points and their readers.

- **Put each simulation system into a phase set of `TickSet`.** Do not order it only against single
  systems of other crates.
- **What a system queues is visible in the next phase.** Commands, spawns and inserts follow this
  rule. A value that a system writes in place is visible at once to a later system.
- **Order systems inside a phase with `after_ignore_deferred`, `before_ignore_deferred` and
  `chain_ignore_deferred`.** They give the order and add no sync point.
- **Order a system of `TickSet::ClientInput` against the sets that apply the requests of the
  packets.** These sets run inside that phase, in this order: `HealthSet::PacketRequests`, the packet
  sets of `DamageSet` from `PacketCollect` to `PacketReport`, `PlayerMotionSet::PacketRequests` and
  `SectionMembershipSet::AfterPlayerMoves`. A system that writes a `HealthRequest`, a hit, a
  `PlayerRequest` or a `Transform` runs `before_ignore_deferred` the set that applies or reads it. The
  hits have `DamageSet::PacketCollect` for that: put the system in it. A system that reads the results
  of all four sets belongs in `TickSet::Decide`.
- **Use a plain `.after`, `.before` or `.chain` only when the body of the later system reads what the
  earlier one queued.** Such an edge adds a sync point, and all systems of the world stop there.
- **Order a set only at its first system when the set has an inner order.** An ignore edge on a set
  makes each member apply the pending commands at its next plain edge.

Check a new order with [`tools/schedule-graph`](../../tools/schedule-graph/README.md). It shows each
sync point and the pairs of systems that have no order.

## Mirrored state

- **A server state that a client mirrors has one projection into packets.** The join, the
  respawn, the dimension change and each later change use that projection. A projection that
  runs only at the join is a defect: the client keeps a stale value after the next change.
- **The server never stores a value that the game mode gives.** It stores the game mode and
  derives the value where a packet, a rule or the player file needs it.
- **A component that records what the client knows covers every field of its packet.** Each path
  that sends the packet or accepts the value from the client updates it.
- **`ChangeGameMode` changes the game mode of a player.** A direct write of `PlayerGameMode` sets a
  state, as a load does: the client gets the packets, but no observer of
  `GameModeChanged` runs.
- **A reason that a plugin writes has no engine writer.** The hooks of `Hidden<R>`, `Unlisted<R>`,
  `HiddenEntity<R>` and `Sees<R>` keep the set `HiddenBy`, and no other code writes it. The engine derives its own
  reason from its own state, and the publisher joins the two. `publish_player_tiles` hides a player
  for `HiddenBy` or for a removed corpse of `Dying`.
- **A fact that a packet states has no second message.** The code that routes the packet updates
  the state, so the order of the queue is the order of the facts.
- **Only the Muxer ends the hold of a viewer that stays.** The codec changes its holders on `Hold`,
  never on an event of the subject. The state of one subject in the Muxer is one record.

## Replies and caches

- **A reply that crosses the dimension boundary names the request that it answers.** The two sides
  run apart, so a reply to an older request can arrive after a newer request.
- **A cache gets the lifetime of an entry from the sender.** A reference count can end an entry only
  when the sender states that the packet owns its whole buffer. Another slice of the same buffer
  also counts as an owner.

- **The log of a column gets each block write in the step of the write.** Do not wait for the next
  broadcast: a player can take the column between the two, and then keeps the old block.
- **A method of the message type decides who gets the message.** `ColumnAudience::reaches` is that
  method for a column change. The edge and the tests call it. A test does not restate the rule.
- **A wait is not a failure.** Work that waits for another column stays wanted. Drop it only when
  its last viewer leaves or when it can never arrive.
- **A stand-in value is not data.** Do not write to the disk a value that comes from a stand-in,
  such as light beside a column of air.

## Packets and hits

- **A client packet takes effect in its observer.** Do not queue its state change for a later
  system: a later packet of the same tick must see it. The hits are the exception: they go to
  `PendingHits` (`docs/damage.md`). When you move one packet to its observer, move every packet
  that reads or writes the same state of the player: the order holds only when all of them apply
  at their arrival.
- **The plugin that owns an index fills it.** `DimensionPlugin` links each entity with a
  `Transform` to its section and owns `LargestEntity`. A consumer of an index does not add or
  initialize it.
- **`PlayerFood`, `FireTicks`, `FrozenTicks`, `PortalCooldown` and `CarriedFileState` are the
  save.** Before you read one of them as live state, find the system that updates it each tick.
- **A hit that depends on another hit uses `PendingHits::push_follow_up`.** Do not add an apply
  point.

## Ticks and budgets

- **Generation and light results apply at the start of a tick, never between ticks.** Applying
  them at a wall-clock moment makes the starting world depend on thread timing.
- **Syncing an unchanged inventory costs at most 3 us per player.** The sync compares slots in
  place and builds a stack value only to send it.
- **A period of real time uses `Instant`, not a count of ticks.** `/tick rate` and `/tick sprint`
  change the length of a tick. A host system reads the time from `WallClockStart`: `Time<Real>` of
  the server advances by one tick for each update. A duration of the game, such as the duration of an effect, stays a
  count of ticks, also when a command takes it in seconds.
- **Do not call `Entities::count_spawned` in each tick.** It reads every entity slot. Count when a
  reader asks for the number.
- **A deadline that measures the network belongs to the tasks of the connection.** Do not measure
  it in a system of the tick. A server loop publishes no clock for it.
- **A network timer stops only for a fault of the server.** A state that the peer can hold, such as
  a full inbound queue, does not stop it.
- **A connection ends when its entity despawns, and each end states its cause.**
  `ServerSideConnection::kick` sends the reason and despawns. `ServerSideConnection::close` takes
  the `EndReason` of a connection that ended. `ServerSideConnection::end` despawns and sends
  nothing. Do not call `try_despawn` on a connection: the metrics then count the cause
  `unspecified`. A caller never counts the end. Do not remove
  `ServerSideConnection`: the entity then stays for the life of the process. The peer or a plugin
  can end a connection at each moment, so a deferred write to its entity uses `try_insert`.
  This is true also for a crate that does not name `ServerSideConnection`: the entity of a
  `Received` packet in the main app is the connection.
- **The bridge is the one place that acts on an `OutboundPlayerPacket`.** `bridge_outbound` picks
  the recipients. Do not act on the message in a step before it: a message of a host system does
  not pass that step.
- **A disconnect is the last entry of the queue of its connection.** The dispatch writes the packets
  before it and then ends the connection. To end a player in the world, write
  `PacketPayload::Disconnect`. A direct `kick` goes out before the packets that wait, and hides the
  reason of an earlier disconnect.
- **The host sends a player only what does not depend on the world of the player.** A menu, the
  inventory, the health and the position go from the dimension world that owns them.
- **The queue of the socket is the only queue of unread packets.** A system that cannot accept a
  packet does not read it. The full queue then holds the peer back. Hold a packet only in a state
  that ends without a packet of the peer, such as `Place::Joining`. Match on the state, not on an
  `Option` that joins several states: a held packet can be the one that ends the state. Such a
  system calls `RawConnection::reader_end` on each pass, because the end of the stream comes after
  the unread packets.
- **A limit on the packets of a peer belongs to its connection.** A limit that connections share
  lets one peer stop the input of the others.
- **The type that owns a queue delivers it on drop.** A wrapper does not flush for it.
