# The `stop` command

Version: see `assets/minecraft/version.json`.

This document states the command `stop`: the tree, the feedback, the result, the start of the
shutdown, and what a player sees during the shutdown. It does not prescribe an architecture.
`persistence.md`, SAVE-SHUTDOWN-001, states the saves of the shutdown.

## 0. Conventions

- **Tree**, **literal**, **source**, **error**: as `command-parser.md` defines them.
- **Online player**, **display name**: as `command-say.md`, section 0, defines them.
- **Player list**, **departure**: as `command-kick.md`, section 0, defines them.
- **Shutdown**: the procedure of `persistence.md`, SAVE-SHUTDOWN-001.
- Provenance labels: `registry.md`, section 0.3. ID prefix: `STOP`. The experiments are in
  section 4.

## 1. Scope

This document states `stop` on a dedicated server. The sources of this document are the server
console, a player, and an entity through `execute`. A command block, a function and the remote
console are out of scope. A shutdown that a signal of the operating system starts is out of
scope; `persistence.md`, SAVE-SHUTDOWN-001, states it.

---

## 2. Tree

### STOP-001: Tree and permission

```
stop                                             owners; restricted; executable
```

- **Behavior:**
  - The root literal `stop` has the check `owners` (`command-permissions.md`, PERM-CMD-001). It
    has no children, and it is executable.
  - A player below the level `owners` gets a tree with no `stop` node. When such a player sends
    `stop`, the command fails with `command.unknown.command`. The context of the error starts at
    position 0 (`commands-packet.md`, CMDP-EXEC-003).
- **Postconditions:** on the wire the literal has the flags `0x25` (`commands-packet.md`).

Provenance: `black_box_confirmed` (experiment STOP-E2: the trees of `join-chatownerprobe` and
`join-chatadminprobe`, and the reply of `stop-admin-denied`). Kind: wire, client agreement.
Confidence: high.

---

## 3. Run

### STOP-002: Feedback and result

- **Behavior:** the command reports success (`commands-packet.md`, CMDP-EXEC-004) with the
  broadcast flag set. The message is the translation `commands.stop.stopping` with no arguments.
  Then the command marks the server for shutdown.
- **Postconditions:**
  - The result of the command is 1, and its success is 1.
  - A player who runs `stop` gets the message as `system_chat`. Each other operator gets the
    `chat.type.admin` message with the display name of the source. A player who is not an
    operator gets no message.
  - From the console, the console prints `Stopping the server`, and each operator gets the
    `chat.type.admin` message with the sender `Server`.
  - Each feedback message reaches its player before the `disconnect` packet of STOP-003.

Provenance: `source_suggested_black_box_confirmed` (experiment STOP-E1, both variants). Kind:
semantic. Confidence: high.

### STOP-003: Start of the shutdown

- **Behavior:**
  1. The run of `stop` does not end the tick. The rest of the tick runs as usual.
  2. The shutdown starts after the end of that tick. It disconnects each player with the
     translation `multiplayer.disconnect.server_shutdown`, and then saves the server
     (`persistence.md`, SAVE-SHUTDOWN-001).
- **Postconditions:**
  - After a restart on the same world, each block and each player has the state at the end of
    the tick of the run. A player that joins again has its position of that tick.
  - A player can get the departures (`command-kick.md`, KICK-005) of other players before its own
    `disconnect`. Whether it gets them is unspecified. A parity test does not compare the
    packets between the feedback of STOP-002 and the `disconnect`.
- **Edge cases:**
  - A second `stop` before the shutdown starts gives its own feedback and has no other effect.
  - The vanilla server disconnects the players one at a time, in the order of the player list.
    The departure of each player occurs before the next player gets its `disconnect`. Thus the
    first player of the list gets no departure, and each other player gets the departures of the
    players before it.
  - The vanilla server writes log lines for each step of the shutdown. Their form is
    unspecified.

Provenance: `source_suggested_black_box_confirmed` (experiment STOP-E1: the shutdown after the
tick, the disconnect text and the state after the restart). `design` for the second `stop`.
Kind: semantic; unspecified for the departures before the `disconnect`. Confidence: high.

---

## 4. Experiments

Each experiment runs on the vanilla dedicated server of the game version of this document, in
offline mode.

| Id | Steps | Observed result | Rules |
|----|-------|-----------------|-------|
| STOP-E1 | Run `tools/vanilla-server/experiments/stop/run.sh <dir> console`, then `run.sh <dir> player`. The script joins the scripted clients `Obs` and then `Bot`, and makes `Bot` an operator. The console puts a gold block at `5 -60 5` and moves `Bot` to `5 -59 7`. The console, or `Bot` through `actions-stop.txt`, runs `stop`. The script starts the server again on the same world, joins `Bot`, reads its position and tests the block. | In the variant `player`, `Bot` gets `system_chat` with `commands.stop.stopping`. In the variant `console`, `Bot` gets the `chat.type.admin` message with the sender `Server`. `Obs` gets no chat message. About one tick later, `Obs` gets `disconnect` with `multiplayer.disconnect.server_shutdown`. Then `Bot` gets, for `Obs`: `system_chat` with `multiplayer.player.left`, `remove_entities`, a `waypoint` untrack and `player_info_remove`. Then `Bot` gets its own `disconnect`. After the restart, `Bot` is at `5.5 -59.0 7.5`, and the gold block is at `5 -60 5`. | STOP-002, STOP-003; `command-kick.md`, KICK-005 |
| STOP-E2 | Run the probe scenario `tools/mcrs_minecraft_probe/scenarios/chat_commands.json`. | The trace `tools/mcrs_minecraft_probe/traces/chat_commands.json` has the tree of `stop` for the player at the level `owners`, no `stop` node for the player at the level `admins`, and the reply `command.unknown.command` to `stop` from that player. | STOP-001 |

---

## Intentional deviations

None.

## Unresolved

None.
