# The `kick` command

Version: see `assets/minecraft/version.json`.

This document states the command `kick`. It states the tree, the parse of the targets and of
the reason, and the disconnect. It also states the feedback, the result and the departure of a
kicked player. It does not prescribe an architecture.

## 0. Conventions

- **Tree**, **literal**, **argument**, **source**, **error**: as `command-parser.md` defines them.
- **Online player**, **display name**, **message text**, **selector part**: as `command-say.md`,
  section 0, defines them. For `kick`, the message text is the characters after the separator
  that follows the targets.
- **Selector permission**: the atom `minecraft:commands/entity_selectors`
  (`command-permissions.md`, PERM-SET-001).
- **Reason**: the text component that the player gets in the `disconnect` packet (KICK-003).
- **Departure**: the removal of a player from the server after its connection closes (KICK-005).
- **Player list**: the list of the online players of the server. A player that joins goes to
  the end of the list.
- Provenance labels: `registry.md`, section 0.3. ID prefix: `KICK`. The experiments are in
  section 4. A step name in a provenance line names a step of the trace of the experiment that
  the line names.

## 1. Scope

This document states `kick` on a dedicated server. An integrated server, its owner and the
errors `commands.kick.singleplayer.failed` and `commands.kick.owner.failed` are out of scope. A
dedicated server never gives these errors.

The sources of this document are the server console, a player, and an entity through `execute`.
A command block, a function and the remote console are out of scope. The team decoration of a
display name is out of scope.

---

## 2. Tree and parse

### KICK-001: Tree

```
kick                                             admins; restricted
└── targets   minecraft:entity, players, many    executable
    └── reason    minecraft:message              executable
```

- **Behavior:**
  - The root literal `kick` has the check `admins` (`command-permissions.md`, PERM-CMD-001). The
    literal is not executable.
  - The argument `targets` has the properties of the flags `0x02`: many entities, players only
    (`argument-entity.md`, ARG-ENT-010). It is executable.
  - The argument `reason` has the parser `minecraft:message`, with no properties. It is
    executable.
- **Postconditions:** on the wire the literal has the flags `0x21`, and each argument has the
  flags `0x06` (`commands-packet.md`).

Provenance: `black_box_confirmed` (experiment KICK-E1: the trees of `join-chatownerprobe` and
`join-chatadminprobe`). Kind: wire. Confidence: high.

### KICK-002: Permission and targets

- **Behavior:**
  - A player below the level `admins` gets a tree with no `kick` subtree. When such a player
    sends `kick A`, the command fails with `command.unknown.command`. The context of the error
    starts at position 0 (`commands-packet.md`, CMDP-EXEC-003).
  - `kick` with nothing after it fails with `command.unknown.command` at the end of the line.
  - The argument `targets` is a player argument (`argument-entity.md`, ARG-ENT-010 and
    ARG-ENT-014). A selector that can find an entity that is not a player fails with
    `argument.player.entities` (`argument-entity.md`, ARG-ENT-DEV-002 for its position).
  - When the search finds no player, the command fails with `argument.entity.notfound.player`.
    Examples: `kick nobody`, `kick @a[name=nobody]`.
  - The command does not test whether a target is alive. Only the search of the selector can
    remove a player with health 0, who sees the death screen until the respawn
    (`argument-entity.md`, ARG-ENT-023).
- **Postconditions:** an error disconnects no player and sends no feedback.
- **Edge cases:** the console runs the command. The only online player `B` has health 0 and has
  not respawned. `kick B`, `kick @a` and `kick @p` find `B`, and the command disconnects `B`.
  `kick @e[type=minecraft:player]` does not find `B`, because `@e` has the alive test. It fails
  with `argument.entity.notfound.player`.

Provenance: `source_suggested_black_box_confirmed` (experiment KICK-E1: `kick-gm-denied`,
`kick-admin-no-target`; experiment KICK-E2: `kick-no-target`, `kick-entities`,
`kick-none-matched`). `source_suggested` for the targets with health 0; ARG-ENT-023 has the
experiment of the search. Kind: client agreement. Confidence: high.

### KICK-003: The reason

- **Behavior:**
  - Without the argument `reason`, the reason is the translation `multiplayer.disconnect.kicked`
    with no arguments and no style.
  - With the argument `reason`, the message text parses as the argument of `say`
    (`command-say.md`, CMD-SAY-003 and CMD-SAY-004). The reason is the message content of
    `command-say.md`, CMD-SAY-005, for the source of the command.
- **Edge cases:**
  - `kick A ` (one space after the targets) fails with `command.unknown.argument`. The error
    position is the position of that space.
  - A message text of 257 code units fails with `argument.message.too_long`, with the arguments
    `257` and `256`.
  - Each source that passes the check of KICK-001 holds the selector permission. Thus the parse
    always reads the selector parts. `kick A go @s now` from the player `Op` gives the reason
    with the text `go `, the display name of `Op` and the text ` now`.
- **Hover in the reason:** the server changes the reason by `login.md`, LOGIN-OTH-006. The
  change removes or shortens some item hovers and some click events.

Provenance: `source_suggested_black_box_confirmed` (experiment KICK-E1: `kick-admin-reason`,
`kick-admin-default`; experiment KICK-E2: `kick-empty-reason`, `kick-reason-257`). Kind: client
agreement. Confidence: high.

---

## 3. Run

### KICK-004: Disconnect and feedback

- **Behavior:** the command takes the targets in the order of the search. For each target `t`:
  1. The server sends `disconnect` to `t` with the reason. After this packet, the server sends
     no other packet to `t` and reads no other packet from `t`. The connection of `t` closes.
  2. The command reports success (`commands-packet.md`, CMDP-EXEC-004) with the broadcast flag
     set. The message is the translation `commands.kick.success` with two arguments: the
     display name of `t`, and the reason.
- **Postconditions:**
  - The result of the command is the count of targets. Its success is 1.
  - A kicked player is not banned. It can join again at once.
  - The departure of each target occurs after the run (KICK-005).
- **Edge cases:**
  - The console runs `kick @a[name=!Op] two` with the players `A`, `B` and the operator `Op`
    online, in the join order `Op`, `A`, `B`. `A` and `B` each get `disconnect` with the
    reason `two`. The console prints `Kicked A: two` and `Kicked B: two`, and the result is 2.
    `Op` gets two `chat.type.admin` messages with the sender `Server`, for `A` and then for
    `B`. Then `Op` gets the two departures of KICK-005, for `A` and then for `B`.
  - A player who kicks itself gets `disconnect` and no feedback, because step 1 closes its
    connection. The other operators get the `chat.type.admin` message.

Provenance: `source_suggested_black_box_confirmed` (experiment KICK-E1: `kick-admin-reason`,
`kick-admin-default`, `kick-console`, `kick-admin-self`; experiment KICK-E2:
`kick-console-two`). Kind: semantic. Confidence: high.

### KICK-005: Departure of a kicked player

- **Behavior:** when the connection of a player closes, the server removes the player. Each
  other online player gets these packets, in this order:
  1. `system_chat` with the translation `multiplayer.player.left` in the colour `yellow`. Its
     argument is the display name of the player. The overlay flag is false.
  2. `remove_entities` with the id of the player entity, when the receiver tracks that entity.
  3. `waypoint` that untracks the player, when the receiver tracks its waypoint.
  4. `player_info_remove` with the UUID of the player.
- **Postconditions:**
  - The server console gets the text of step 1, `<name> left the game`.
  - The departure saves the player (`persistence.md`, SAVE-PLAYER-001).
  - The departures of one run occur in the order of KICK-004. The tick of a departure is
    unspecified, but it is not before the end of the run.
  - The place of step 2 in the order is free, inside the bounds of `player-list.md`,
    PLIST-DEP-002.
- **Edge cases:** the vanilla server also writes a log line with the name and the reason. The
  form of that line is unspecified.

Provenance: `source_suggested_black_box_confirmed` (experiment KICK-E1 and KICK-E2: the
`multiplayer.player.left` messages after the feedback; `command-stop.md`, experiment STOP-E1:
the order of steps 1 to 4). Kind: semantic; unspecified for the tick of the departure and for the
place of step 2. Confidence: high.

---

## 4. Experiments

Each experiment runs on the vanilla dedicated server of the game version of this document, in
offline mode.

| Id | Steps | Observed result | Rules |
|----|-------|-----------------|-------|
| KICK-E1 | Run the probe scenario `tools/mcrs_minecraft_probe/scenarios/chat_commands.json`. It joins players at the levels `owners`, `admins` and `gamemasters`, and one player who is not an operator. The `kick-*` steps send `kick` from the player at the level `gamemasters`, from the player at the level `admins` and from the console. | The trace `tools/mcrs_minecraft_probe/traces/chat_commands.json` has the trees, the replies, the `disconnect` reasons, the `chat.type.admin` messages and the `multiplayer.player.left` messages of the rules. | KICK-001 to KICK-005 |
| KICK-E2 | Run the probe scenario `tools/mcrs_minecraft_probe/scenarios/kick_parse.json`. It joins a player at the level `admins` and two players who are not operators, and sends the parse errors of the rules. The console kicks the two other players with one command. | The trace `tools/mcrs_minecraft_probe/traces/kick_parse.json` has the errors, the console output in the order of the targets, the result 2, and the two departures after the two feedback messages. | KICK-002 to KICK-005 |

---

## Intentional deviations

None.

## Unresolved

None.
