# Difficulty: behavioural specification

| Field | Value |
|-------|-------|
| Packets | PLAY, clientbound: `change_difficulty` 11. PLAY, serverbound: `change_difficulty` 4, `lock_difficulty` 29 |

Version: see `assets/minecraft/version.json`. Source of the packet ids:
`assets/mcrs/reports/packets.json`.

This document states the difficulty of a world: where its value comes from, the lock, the
packets that carry it and the command `difficulty`. It does not state what the difficulty
changes in the game, for example hunger (`hunger.md`) or the spawn of monsters. It does not
prescribe an architecture.

## 0. Conventions

- **Difficulty**: one of four values. The table gives the name, the id and the display name of
  each value.

| Name | Id | Display name |
|------|----|--------------|
| `peaceful` | 0 | the translation `options.difficulty.peaceful` |
| `easy` | 1 | the translation `options.difficulty.easy` |
| `normal` | 2 | the translation `options.difficulty.normal` |
| `hard` | 3 | the translation `options.difficulty.hard` |

- **World difficulty**: the difficulty of the world. A world has one world difficulty. All its
  dimensions use it.
- **Lock**: a Boolean of the world. When the lock is true, a client request does not change the
  world difficulty (DIFF-REQ-001).
- **Hardcore flag**: a Boolean of the world.
- **Difficulty setting**: a setting of the server configuration. It is not a part of the world.
- **Dedicated server**: a server that runs with a server configuration and without a client in
  the same process.
- **Integrated server**: a server that a client runs for a singleplayer world. Its **owner** is
  the player of that client. An integrated server has no difficulty setting.
- **Gamemaster**: a player whose permissions include the command level `gamemasters`
  (`command-permissions.md`, section 3).
- **Tree**, **source**, **error**: as `command-parser.md` defines them.
- **Admin broadcast**: as `commands-packet.md`, CMDP-EXEC-004, defines it.
- Provenance labels: `registry.md`, section 0.3. ID prefix: `DIFF`. The experiments are in
  section 6.

---

## 1. The value

### DIFF-VAL-001: Storage

- **Behavior:** the world difficulty, the hardcore flag and the lock are the three keys of
  `difficulty_settings` in `level.dat` (`persistence.md`, SAVE-LEVEL-001). A save writes their
  current values. A load reads them.
- **Postconditions:** the lock and the hardcore flag keep their values over a stop and a start.

Provenance: `source_suggested_black_box_confirmed`. Kind: semantic. Confidence: high.
Experiment DIFF-E1: the lock is true at the stop of start 1. After start 2, the first
`change_difficulty` packet has the lock true.

### DIFF-VAL-002: The difficulty setting

- **Behavior:** this rule applies to a dedicated server.
  - The default of the difficulty setting is `easy`.
  - The setting accepts a name or an id of the table of section 0.
- **Postconditions:** a server configuration that does not give the setting gives `easy`.

Provenance: `source_suggested_black_box_confirmed`. Kind: semantic. Confidence: high.
Experiment DIFF-E1: `server.properties` has no `difficulty` line. After the join, the first
`change_difficulty` packet has the id 1, and the command `difficulty` replies
`commands.difficulty.query` with `options.difficulty.easy`.

### DIFF-VAL-003: The value at each start

- **Behavior:** a dedicated server sets the world difficulty to the difficulty setting at each
  start. It does this after it loads or makes the world, and before the first tick. It ignores
  the lock. The rule of DIFF-VAL-004 applies.
- **Postconditions:**
  - A change of the world difficulty by a command or a request lasts until the next start.
  - The start does not change the lock.

Provenance: `source_suggested_black_box_confirmed`. Kind: semantic. Confidence: high.
Experiment DIFF-E1: start 1 ends with the world difficulty `peaceful` and the lock true. Start 2
has no `difficulty` line in `server.properties`. Its first `change_difficulty` packet has the id
1 and the lock true.

### DIFF-VAL-004: A hardcore world

- **Behavior:** when the hardcore flag is true, the world difficulty is always `hard`. Each set of
  the world difficulty (DIFF-VAL-003, DIFF-REQ-001, DIFF-CMD-003) sets `hard`, whatever value it
  names.
- **Postconditions:** the difficulty setting has no effect on a hardcore world.

Provenance: `source_suggested_black_box_confirmed`. Kind: semantic. Confidence: high.
Experiment DIFF-E1, start 3: a new world with `difficulty=peaceful` and `hardcore=true`. The
first `change_difficulty` packet has the id 3, and `difficulty` replies with
`options.difficulty.hard`. For the reply of `difficulty easy` in this world, see DIFF-DEV-001.

### DIFF-VAL-005: The start of an integrated server

- **Behavior:** at the start of an integrated server, the server does not set the world
  difficulty. The world difficulty and the lock are the values that the load reads
  (DIFF-VAL-001). The rule of DIFF-VAL-004 applies to each later set.
- **Postconditions:** a change of the world difficulty on an integrated server lasts over a stop
  and a start, because the save writes it.
- **Edge cases:** the client gives the world difficulty of a new world when it makes the world.
  The screen that makes a world is out of scope of this document.

Provenance: `source_suggested_black_box_confirmed`. Kind: semantic. Confidence: high.
Experiment DIFF-E2: a dedicated server makes a world with the setting `hard`. The vanilla client
opens this world with its integrated server, and `difficulty` replies `hard`. The client sets
`normal` and closes the world. The save holds `normal`. The client opens the world again, and
`difficulty` replies `normal`.

---

## 2. Packets

### DIFF-WIRE-001: Clientbound `change_difficulty`

- **Behavior** (kind: wire): the fields are in this order:

| Field | Type | Value |
|-------|------|-------|
| difficulty | VarInt | the id of the world difficulty |
| locked | Boolean | the lock |

Provenance: `source_suggested_black_box_confirmed`. Kind: wire. Confidence: high. Experiment
DIFF-E1: the bodies `01 00`, `02 00`, `02 01`, `03 01`, `00 01`, `00 00` and `03 00` arrive, each
after the change that it states.

### DIFF-WIRE-002: When the server sends `change_difficulty`

- **Behavior:** at the end of each tick, these conditions must be true for each online player:
  1. The player received a `change_difficulty` after its `login` packet.
  2. The player received a `change_difficulty` after its last `respawn` packet that names a
     dimension other than its dimension before the `respawn`. This includes a respawn after
     death in another dimension (`player-death.md`) and a change of dimension
     (`dimension-change.md`).
  3. The last `change_difficulty` that the player received carries the world difficulty and the
     lock of the end of the tick.
- **Postconditions:** a tick can end with a world difficulty or a lock that differs from its
  value at the start of the tick. Then each online player receives `change_difficulty` in that
  tick. The sets are those of DIFF-VAL-003, DIFF-REQ-001, DIFF-REQ-002 and DIFF-CMD-003.
- **Unspecified** (kind: unspecified): a parity test compares only the conditions 1 to 3.
  - The number of packets in one tick. The server can send one packet for two or more sets in
    one tick. The server can send a packet when no value changes, for example after a set of the
    current value or after a `respawn` in the same dimension.
  - The order of `change_difficulty` and the other packets of the same tick, for example the
    feedback of a command. The conditions 1 and 2 are the only order that the rule requires.
  - The values of a packet that is not the last `change_difficulty` of the tick for that player.
    For example, the packet after a `respawn` can carry the values of the start of the tick.
- **Edge cases:**
  - Two accepted requests in one tick ask for `normal` and then `hard`. A player can receive two
    packets or one packet. The last packet carries `hard`.
  - A player arrives in a dimension in the tick in which a command in another dimension sets
    the world difficulty. The packet after the `respawn` can carry the old value. Then a later
    packet of the same tick must carry the new value (condition 3).

Provenance: `source_suggested_black_box_confirmed`. Kind: semantic, with the unspecified parts
above. Confidence: high.

The reference client holds a difficulty and a lock. These packets change the values that it
holds:

- `change_difficulty` sets both values to the values of the packet. The client keeps no
  history.
- `login` sets the difficulty to `normal` and the lock to false.
- A `respawn` that names another dimension keeps the difficulty and sets the lock to false.
- A `respawn` that names the same dimension keeps both values.

The conditions 1 and 2 follow from the second and the third item. The client reads the two
values only for display. The world options screen (the button
`options.worldOptions.button` of the pause screen) shows the difficulty button, the lock button
and their active state. The tooltip of an item with the data of an entity shows
`item.spawn_egg.peaceful` when the difficulty is `peaceful` and the entity cannot exist in
`peaceful`. Chat does not read the two values.

The rule does not require these behaviours of the reference, because no observer sees them:

- The packet arrives before the feedback of the command. The feedback goes to chat, and chat
  does not read the two values.
- Each accepted set sends its own packet, also when no value changes. A packet with the values
  that the client holds changes no client value. When the world options screen is open, each
  packet sets the label of the difficulty button to the received difficulty. A selection that the
  player did not apply stays the value that the button applies. So such a packet can only hide
  that selection.
- The packet after a `respawn` carries the values of that moment. Only the last packet of a tick
  decides the client values.

Experiment DIFF-E1: both clients receive a packet after each accepted request and each
`difficulty <name>` that succeeds, in the tick of the set. The first packet of the join follows
`login`. No packet follows the ignored requests or the failed `difficulty hard`. In start 3,
`difficulty easy` changes no value and sends `03 00` again, as the unspecified part permits. The
expected behaviour for this command is a failure that changes no value (DIFF-DEV-001). The arrival
in a dimension: `dimension-change.md`, DIM-CHG-E1.

### DIFF-WIRE-003: Serverbound packets

- **Behavior** (kind: wire):
  - `change_difficulty` has one field: the difficulty, a VarInt id.
  - `lock_difficulty` has one field: the lock, a Boolean.
  - When the id of `change_difficulty` is not in the table of section 0, the server ignores the
    packet. See DIFF-DEV-002.

Provenance: `source_suggested_black_box_confirmed`. Kind: wire. Confidence: high. Experiment
DIFF-E1: the bodies `02`, `03`, `01` and `00` give the results of DIFF-REQ-001 and
DIFF-REQ-002. The rule for an unknown id is `design` (DIFF-DEV-002).

---

## 3. Client requests

### DIFF-REQ-001: A request to change the difficulty

- **Behavior:** the server receives `change_difficulty` from a player.
  - When the player is not a gamemaster and not the owner of an integrated server, the server
    ignores the request.
  - When the player is a gamemaster or the owner, and the lock is true, the server ignores the
    request.
  - Otherwise the server sets the world difficulty to the requested value (DIFF-VAL-004).
- **Postconditions:** an ignored request does not change the world difficulty or the lock. The
  player stays connected and receives no chat message.
- **Unspecified** (kind: unspecified):
  - A `change_difficulty` to the player after an ignored request. DIFF-WIRE-002 permits a packet
    when no value changes.
  - A log line for an ignored request.

Provenance: `source_suggested_black_box_confirmed`. Kind: semantic. Confidence: high.

Experiment DIFF-E1: the request `03` of `Obs` changes nothing, and the reference logs one warning.
The request `02` of the operator `Bot` sets `normal`. The request `03` of `Bot` with the lock true
changes nothing, and the reference logs nothing for it.

The rule for the owner of an integrated server is `source_suggested`. The client tool cannot press
a button of the world options screen, so no experiment sends this request from an owner who is not
a gamemaster.

The postconditions state only what a player sees. A `change_difficulty` in reply changes no client
value (DIFF-WIRE-002), so the rule permits it. No observer of the client reads the log of the
server, so the rule does not require a log line.

### DIFF-REQ-002: A request to set the lock

- **Behavior:** the server receives `lock_difficulty` from a player.
  - When the player is not a gamemaster and not the owner of an integrated server, the server
    ignores the request.
  - Otherwise the server sets the lock to the value of the request. A gamemaster or the owner
    can set the lock to false.
- **Postconditions:** an ignored request does not change the world difficulty or the lock. The
  player stays connected and receives no chat message. The unspecified parts of DIFF-REQ-001
  apply.
- **Edge cases** (kind: client agreement): the vanilla client sends `change_difficulty` and
  `lock_difficulty` from the world options screen. The pause screen opens this screen in each
  world, on an integrated server and on a dedicated server.
  - The difficulty button and the lock button of the screen are active only when all of these
    conditions are true:
    1. The client holds the command level `gamemasters`, or its player is the owner of the
       integrated server.
    2. The lock that the client holds is false.
    3. The world is not a hardcore world.
  - The client sends the requests only when the player applies the changes of the screen.
  - The client sends `change_difficulty` only when the selected difficulty is not the
    difficulty that the client held when the screen opened.
  - The client sends `lock_difficulty` only with true. Before it sends the request, it asks the
    question `difficulty.lock.question` with the selected difficulty.
  - When the player applies both changes, the client sends `change_difficulty` and then
    `lock_difficulty`, one after the other. DIFF-REQ-003 states the result.
  - Each other request comes from another client, for example `lock_difficulty` with false, or a
    request of a player who is not a gamemaster.

Provenance: `source_suggested_black_box_confirmed`. Kind: semantic. Confidence: high.

Experiment DIFF-E1: `lock_difficulty` false from `Obs` changes nothing, and the reference logs
nothing. From `Bot`, true, false and true each take effect. The rule for the owner of an
integrated server is `source_suggested`, for the reason of DIFF-REQ-001.

The edge cases are `source_suggested`. A dedicated server receives the requests from the vanilla
client. The pause screen opens the world options screen on each server, and its buttons send the
requests for a gamemaster.

### DIFF-REQ-003: Two or more requests in one tick

- **Behavior:** the server applies the requests of one player in the order in which they
  arrive. Each request reads the lock that the earlier requests left.
- **Postconditions:** before the tick, the lock is false. In one tick, a gamemaster sends
  `change_difficulty` with `hard` and then `lock_difficulty` with true. At the end of the tick,
  the world difficulty is `hard` and the lock is true. Each online player receives these values,
  as DIFF-WIRE-002 states. The world options screen then shows `hard` with the lock true.
- **Edge cases:**
  - In one tick, a gamemaster sends `lock_difficulty` with true and then `change_difficulty`.
    The lock is true when the second request arrives, so the server ignores it (DIFF-REQ-001).
  - Requests of two or more players arrive in one tick. The result is the result of one order of
    all the requests, in which the requests of each player keep their order. The rule does not
    state which order.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium.

The reference puts the requests of all connections in one queue, and handles them in the order of
arrival. Experiment DIFF-E1 sends each request in a different tick, so no experiment confirms two
requests in one tick. The edge case of two players is `design`: a player does not control the
order of arrival against another connection.

The vanilla client sends `change_difficulty` and then `lock_difficulty` when the player applies
both changes (DIFF-REQ-002), after the question `difficulty.lock.question` with the selected
difficulty. When the server applies the lock first, the world stays at the old difficulty with the
lock true. The player sees the old difficulty, and no button of the client sets the lock to false.

---

## 4. The command `difficulty`

### DIFF-CMD-001: Tree

```
difficulty                    require command_level gamemasters; executable
├── peaceful                  executable
├── easy                      executable
├── normal                    executable
└── hard                      executable
```

Provenance: `source_suggested_black_box_confirmed`. Kind: wire. Confidence: high. Experiment
DIFF-E1: the console runs `difficulty`, `difficulty hard`, `difficulty peaceful` and
`difficulty easy`. The permission level is in `command-permissions.md`, section 4.

### DIFF-CMD-002: The query

- **Behavior:** `difficulty` with no value sends `commands.difficulty.query` to the source. Its
  argument is the display name of the world difficulty. It is not an admin broadcast.
- **Postconditions:** the result is the id of the world difficulty.

Provenance: `source_suggested_black_box_confirmed`. Kind: semantic. Confidence: high. Experiment
DIFF-E1: the reply is "The difficulty is Easy". `execute store result` stores 1.

### DIFF-CMD-003: A set

- **Behavior:** `difficulty <name>`:
  - When the world difficulty already is `<name>`, the command fails with
    `commands.difficulty.failure`. Its argument is the display name of `<name>`.
  - Otherwise the command sets the world difficulty to `<name>`. It ignores the lock. Then it
    sends `commands.difficulty.success` with the display name of `<name>`, as an admin
    broadcast.
- **Postconditions:**
  - The result of a set is 0. The success flag is 1.
  - The command does not change the difficulty setting, so DIFF-VAL-003 applies at the next
    start.
  - The command does not change the lock.
- **Edge cases:** two sources in two different dimensions run `difficulty <name>` with the same
  `<name>` in one tick. Before that tick, the world difficulty is not `<name>`. The world is not
  a hardcore world: in a hardcore world, each command fails as DIFF-DEV-001 states.
  - Each command compares `<name>` with the world difficulty at the start of the tick. So both
    commands succeed.
  - Each command sends its own `commands.difficulty.success` and its own admin broadcast.
  - The server sets the world difficulty one time. Each online player receives the new value
    in that tick, as DIFF-WIRE-002 states.

Provenance: `source_suggested_black_box_confirmed`. Kind: semantic. Confidence: high.

Experiment DIFF-E1: with the lock true, `difficulty hard` replies "The difficulty has been set to
Hard", and the packet is `03 01`. A second `difficulty hard` fails with "The difficulty did not
change; it is already set to Hard". `execute store result … store success …` of
`difficulty peaceful` stores 0 and 1. The operator `Bot` receives the admin broadcast, and `Obs` does not.

The edge case is `design`. Kind: deviation (DIFF-DEV-003). The edge case does not state the number
of packets or their order before the feedback, because no client value shows them (DIFF-WIRE-002).

---

## 5. Intentional deviations

### DIFF-DEV-001: A set in a hardcore world

- **Reference behaviour:** in a hardcore world, `difficulty easy` replies
  `commands.difficulty.success` with `options.difficulty.easy`. The world difficulty stays
  `hard`, and each player receives `change_difficulty` with the id 3.
- **mcrs behaviour:** in a hardcore world, `difficulty <name>` compares `hard` with the world
  difficulty. Because the world difficulty is always `hard`, the command fails with
  `commands.difficulty.failure` and the display name of `hard`. It changes no value. A
  `change_difficulty` after the command is permitted, as DIFF-WIRE-002 states.
- **Reason:** the reference reply states a change that does not occur.

Provenance: `design`. Kind: deviation. Confidence: high. Experiment DIFF-E1, start 3, shows the
reference behaviour: "The difficulty has been set to Easy", then "The difficulty is Hard".

### DIFF-DEV-002: An unknown id in a request

- **Reference behaviour:** the server maps an id outside 0 to 3 to the positive remainder of the
  id divided by 4.
- **mcrs behaviour:** the server ignores the request (DIFF-WIRE-003).
- **Reason:** a request with a malformed field does not change the world. The vanilla client
  sends only the ids of the table.

Provenance: `design`. Kind: deviation. Confidence: high.

### DIFF-DEV-003: Two sets of one value in two dimensions in one tick

- **Reference behaviour:** the commands run one after the other. The first command sets the
  world difficulty. The second command finds the new value. It fails with
  `commands.difficulty.failure` and sends no admin broadcast.
- **mcrs behaviour:** each command compares `<name>` with the world difficulty at the start of
  the tick, so both commands succeed (DIFF-CMD-003, edge cases). The server sets the world
  difficulty one time, and each online player receives the new value in that tick
  (DIFF-WIRE-002).
- **Reason:** a dimension does not see a set from another dimension until the end of the tick.
  A second set of the same value does not change the world, so the server applies it one time.
  The world difficulty and the values that each client holds at the end of the tick are the same
  as in the reference.
- **Visible to the client:** the source of the second command sees "The difficulty has been set
  to Hard" in place of "The difficulty did not change; it is already set to Hard". An operator
  sees two admin broadcasts.

Provenance: `design`. Kind: deviation. Confidence: high.

---

## 6. Experiments

| Id | Tool | Inputs | Covers |
|----|------|--------|--------|
| DIFF-E1 | `tools/vanilla-server/experiments/difficulty/run.sh` | `actions-obs.txt`, `actions-bot.txt`, the console lines of `run.sh` | DIFF-VAL-001 to 004, DIFF-WIRE-001 to 003, DIFF-REQ-001 and 002, DIFF-CMD-001 to 003, DIFF-DEV-001 |
| DIFF-E2 | `tools/vanilla-server/experiments/difficulty/integrated.sh` | a world of a dedicated server with `difficulty=hard` and commands on; `integrated-1.txt` and `integrated-2.txt` of the vanilla client with its integrated server | DIFF-VAL-005 |

The README of the tool states the three starts and the steps of each.

## 7. Unresolved

None.
