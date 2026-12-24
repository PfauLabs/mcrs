# Lag compensation and reach: design

Design note for what a client applied (#93) and for reach against what the client saw (#95).
Behaviour comes from `docs/spec/client-knowledge.md` (CK), `docs/spec/reach.md` (RCH) and
`docs/spec/movement-checks.md` (MVC). `docs/rfd/0073-client-checks-and-play-pings.md` states the
levels of the checks and the rules for the play pings. This note states the scheme that the code
follows now.

## 1. The packets of one client tick

`MoveGuard` keeps two facts of the client tick of one connection: a move packet came, and a position
came. A `client_tick_end` clears both. The reader of the connection owns the guard. It gives each play
packet to the guard in stream order, after the frame decode:

- A second position disconnects the client (MVC-VAN-003).
- The guard refuses another second move packet, and the bridge drops it.

The verdict travels in `ReceivedPacket`, and the bridge applies it. The reader of a
server connection has the guard from the start, and the guard starts again when the client leaves
the play state.

## 2. The order of packets

`InboundPlayerPacket` has `arrival`. The bridge copies it at the arrival of the packet. Before a
dimension gets the packets of one tick, the router sorts them by arrival, with the session as the
tie break (PHY-ORD-018). The handlers of the dimension see the packets in that order.

The hits of client packets apply at the packet apply point, before the entity pass, in arrival
order. The hits of the pass apply after the pass, in sorted order. `DamageSet` of
`mcrs_minecraft_engine_damage` has the two points; `docs/damage.md` section 4 states them.

## 3. Decisions

- No knowledge state for each pair of a viewer and an entity.
- The packets of one tick apply in the order of arrival.
- The server does not predict the movement of a player yet (#94). Thus the client knowledge of #93
  does not block the knockback of a player.

## 4. Rejected

| Idea | Reason |
|------|--------|
| order by the time that the client saw | more state than the arrival order, for a result that an observer cannot tell apart |

## 5. Open points

- The reach check uses the baseline: the eye to the target box, the range plus 3.0. It does not use
  the positions that the client saw (#95).
- The client knowledge of applied changes (#93).
- Experiments of CK and RCH wait for their tools (#1103).
- Some handlers, for example the inventory input, still take exclusive world access through a
  queued closure (#1099).
