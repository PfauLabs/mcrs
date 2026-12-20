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

- **Behavior:** a player receives `change_difficulty` with the current values:
  1. when it joins, directly after the `login` packet of the PLAY state
     (`command-gamemode.md`);
  2. when it respawns after death (`player-death.md`);
  3. when it changes dimension (`dimension-change.md`, DIM-CHG-003, step 2);
  4. when a set of the world difficulty occurs (DIFF-VAL-003, DIFF-REQ-001, DIFF-CMD-003). Each
     online player receives it, also when the value did not change. The one exception: two
     commands `difficulty <name>` of one value from two dimensions in one tick send one packet
     (DIFF-CMD-003, edge cases). Each accepted request of DIFF-REQ-001 sends its own packet;
  5. when a set of the lock occurs (DIFF-REQ-002). Each online player receives it.
- **Postconditions:**
  - A set of the world difficulty sends the packet before the feedback of the command.
  - A request that the server ignores sends no packet. A command that fails sends no packet.

Provenance: `source_suggested_black_box_confirmed`. Kind: wire. Confidence: high. Experiment
DIFF-E1: both clients receive a packet after each accepted request and each `difficulty <name>`
that succeeds. The operator receives the packet before the `system_chat` of the admin
broadcast, in the same tick. No packet follows the ignored requests or the failed
`difficulty hard`. In start 3, `difficulty easy` sends `03 00` again. The arrival in a
dimension: `dimension-change.md`, DIM-CHG-E1.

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
    ignores the request. It logs a warning with the name of the player and the requested
    difficulty.
  - When the player is a gamemaster or the owner, and the lock is true, the server ignores the
    request. It logs nothing.
  - Otherwise the server sets the world difficulty to the requested value (DIFF-VAL-004).
- **Postconditions:** the server sends no reply to the player that it ignores.

Provenance: `source_suggested_black_box_confirmed`. Kind: semantic. Confidence: high.
Experiment DIFF-E1: the request `03` of `Obs` changes nothing and logs one warning. The request
`02` of the operator `Bot` sets `normal`. The request `03` of `Bot` with the lock true changes
nothing, and the log has no line for it. The rule for the owner of an integrated server is
`source_suggested`. The client tool cannot press a button of the options screen, so no
experiment sends this request from an owner who is not a gamemaster.

### DIFF-REQ-002: A request to set the lock

- **Behavior:** the server receives `lock_difficulty` from a player.
  - When the player is not a gamemaster and not the owner of an integrated server, the server
    ignores the request. It logs nothing.
  - Otherwise the server sets the lock to the value of the request. A gamemaster or the owner
    can set the lock to false.
- **Edge cases** (kind: client agreement): the vanilla client sends `change_difficulty` and
  `lock_difficulty` only from the options screen of a singleplayer world. A dedicated server
  receives them only from another client.

Provenance: `source_suggested_black_box_confirmed`. Kind: semantic. Confidence: high.
Experiment DIFF-E1: `lock_difficulty` false from `Obs` changes nothing and logs nothing. From
`Bot`, true, false and true each take effect. The rule for the owner of an integrated server is
`source_suggested`, for the reason of DIFF-REQ-001.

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
  - The server sets the world difficulty one time. Each online player receives one
    `change_difficulty` for the two commands, before the feedback of each command.

Provenance: `source_suggested_black_box_confirmed`. Kind: semantic. Confidence: high.
Experiment DIFF-E1: with the lock true, `difficulty hard` replies "The difficulty has been set
to Hard", and the packet is `03 01`. A second `difficulty hard` fails with "The difficulty did
not change; it is already set to Hard". `execute store result … store success …` of
`difficulty peaceful` stores 0 and 1. The operator `Bot` receives the admin broadcast, and
`Obs` does not. The edge case is `design`. Kind: deviation (DIFF-DEV-003).

---

## 5. Intentional deviations

### DIFF-DEV-001: A set in a hardcore world

- **Reference behaviour:** in a hardcore world, `difficulty easy` replies
  `commands.difficulty.success` with `options.difficulty.easy`. The world difficulty stays
  `hard`, and each player receives `change_difficulty` with the id 3.
- **mcrs behaviour:** in a hardcore world, `difficulty <name>` compares `hard` with the world
  difficulty. Because the world difficulty is always `hard`, the command fails with
  `commands.difficulty.failure` and the display name of `hard`. It sends no packet.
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
  difficulty one time, and each online player receives one `change_difficulty`.
- **Reason:** a dimension does not see a set from another dimension until the end of the tick.
  A second set of the same value does not change the world, so the server applies it one time.
  The world difficulty and the packets that each player receives are the same as in the
  reference.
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
