# RFD 73: Client checks and play pings

- Authors: andreypfau
- State: published
- Labels: network, movement, architecture
- Amended by: RFD 88 (determinations 1 and 3: a `ping` confirms scenery while a player joins)

This RFD states which checks of a client are always on, which ones are plugins, and when the server
sends a `ping` in the play state. Read it before you add a check of the movement or of the reach, or
a packet that a check must follow.

## Terms

- **Check**: code that compares what a client sends with what a legit client can send.
- **Client knowledge**: the record of the changes that a client has applied
  (`docs/spec/client-knowledge.md`).
- **Tracked change**: a clientbound packet that a check must place in time (CK-SET-001).
- **Play ping**: a `ping` that the server sends in the play state to learn what a client has
  applied.

## Problem

The server sent a play ping in each tick in which a connection got a packet, and one more after the
last one. In a hub where players see each other move, almost each tick has a packet. With 2000
players this was up to 40 000 pings and 40 000 answers each second.

The rate was only the symptom. There were two causes:

- **The trigger was the traffic.** A chat line or the movement of another player caused a ping. A
  ping has a use only around a tracked change.
- **No code used the answers.** No system read the acknowledged tick or the state of a change. Each
  report of a check went to the trace log. The one effect was a disconnect after 2400 pings without
  an answer, and the `keep_alive` finds a lost connection without it.

The vanilla server sends no `ping`, and it ignores each `pong`.

## Determination

1. **The server sends no play ping until a check reads the answers.** The pings, the log of the
   changes and the tick rate check are deleted. Each report without a reader is deleted too: the
   report of MVC-CHK-020 for a second move, the report rows of MVC-CHK-023, the silent ticks of
   MVC-TICK-004 and the unknown answer of MVC-LAT-011. The rules stay in the specification. Their
   code returns in the pull request of the first check that reads it. The guard no longer
   drops a `player_input` that comes before the client has loaded. A handler of that packet reads
   `UnloadedClient` itself, as the handler of the shift key does.

   **Amended by RFD 88.** While a player joins, the edge sends a `ping` after a group of scenery. Its
   reader is the window for the bytes in flight, not a check. After the join, the statement above applies.
2. **There are three levels of checks.** No switch turns "the anticheat" on or off.

   | Level | Content | Play pings | Presence |
   |---|---|---|---|
   | Protocol | the form of a packet, the packets of one client tick, the accept of a teleport | no | always on |
   | Vanilla checks | speed, collision and flight, as MVC-VAN-008 to MVC-VAN-015 state | no | a plugin of the default group; a hub disables it |
   | Lag-compensated checks | the prediction of the movement (#94), the reach against what the client saw (#95) | yes | a plugin |

   Only the first level exists now. Thus a client can fly, pass through blocks and move at any
   speed.
3. **A check brings the data that it needs.** The plugin of a lag-compensated check adds the client
   knowledge. An operator cannot turn on such a check without its data. A server without such a
   check has no record and no ping.

   **Amended by RFD 88.** A server without such a check has no ping after the join of a player. It still
   has no record.

   **Amended: an observer of the movement needs no ping.** `MoveCheckPlugin` predicts each client tick
   and only writes to the log. It never corrects, moves, cancels or disconnects. It is off by default,
   and `MCRS_MOVE_CHECK` adds the plugin. A server without the plugin has no observer and no cost.

   Without a ping, the server does not know when a client applies a change. The observer assumes that
   a client applies a change in at most 40 client ticks. In this window it accepts the movement with
   the change and without it. It skips a client tick when a block near the player changed in the last
   40 ticks, when a living entity is near, or when the model does not cover the place.

   The reason is the result of a mistake. A wrong assumption in an observer costs one false log line.
   A wrong assumption in a check that answers costs a player a setback. Thus a check that sends a
   setback still needs the pings, and the other determinations of this RFD apply to it.
4. **`MoveGuard` is mandatory for each connection.** It holds the rules for the packets of one client
   tick (`docs/lag-compensation.md`). The reader of the connection owns it, because it needs only the
   packets of that connection. Each reader of a server connection has it from the start, so no
   plugin can remove these rules, and no packet of the play state passes before them.
5. **A `pong` is an ordinary packet.** The bridge raises it as each other packet.

## Rules for the client knowledge

The code that brings back the play pings obeys these rules.

1. **The knowledge belongs to the connection.** The host queues the columns and the entity records,
   so only the host knows the order of the packets. A dimension selects the checks that run for its
   players.
2. **A change of the dimension resets nothing.** The ids, the pings without an answer and their
   order last as long as the play state. When the ids start again, a late answer from a hub
   acknowledges a new ping in an arena.
3. **The start of the tracking has a ping of its own.** Before its answer, each value is unknown.
   After the tracking stops, the server still consumes the late answers.
4. **The server matches the answers in the order of the connection** (CK-BRK-003). A match by the id
   alone takes the answers of another sender.
5. **A ping goes only around a tracked change.** Each type of clientbound packet has a class through
   a `match` without a wildcard, so a new packet without a class does not compile. The deleted list
   lacked `block_changed_ack`, `ticking_state` and `ticking_step`, and the ping of each tick hid
   that.
6. **A ping must not overtake its change.** The entity records wait in the deferred lane of the
   writer, and other packets pass them (`docs/replication.md`). A check of the reach needs a ping in
   the same lane.
7. **A late answer has a budget of a few seconds.** A client that delays each answer can ignore each
   knockback. After the budget, the server sends a setback. This limit is different from the limit
   that protects the memory.
8. **The record has a limit in bytes** (CK-BRK-009). An answer trims the record. A
   `client_tick_end` must not be the only trigger, because a client can stop sending it.

## What the specifications must change

The first step of #93 changes these rules. This RFD does not change them, because the numbers depend
on the check that reads the answers.

| Rule | Reason |
|---|---|
| MVC-LAT-002 | A probe at the end of each server tick brings the cost back. The tick rate check states the longest gap between two probes that it accepts. |
| MVC-LAT-012, CK-BRK-008 | A limit of 2400 probes becomes 40 minutes when the server sends one probe each second. |
| CK-INV-001, MVC-INV-001 | They accept any latency, or any latency below the limit of the probes. The budget of rule 7 is shorter. |

## Open question

A dimension creates the changes of blocks, and the host creates the packets of columns and entities.
The prediction needs one sequence that numbers both. #94 must decide who numbers a change.

## Options that we did not take

- **A setting that turns the pings off.** The log of the changes shrank only at an answer, so it
  grew without a limit. The cost stayed the default for a result that nobody reads.
- **A lower rate, such as one ping in 10 ticks.** Each window becomes wider, also the window of a
  knockback. A check then accepts more.
- **An optional component with the old pings.** The prediction needs the number of the applied
  changes and of the seen changes for each client tick, not one acknowledged tick. The API would
  break again.
- **One anticheat plugin with all checks.** A hub could not take the cheap vanilla checks without
  the pings.
