# The commands `msg`, `tell`, `w` and `me`

Version: see `assets/minecraft/version.json`.

This document states the private message commands `msg`, `tell` and `w`, and the emote command
`me`. It states the trees, the parse of the targets and of the message, and the packets. It also
states the result and the console output. It does not prescribe an architecture.

## 0. Conventions

- **Tree**, **literal**, **argument**, **source**, **error**: as `command-parser.md` defines them.
- **Online player**, **display name**, **player run**, **message text**, **selector part**:
  as `command-say.md`, section 0, defines them. For `me`, the message text is the characters
  after `me `. For `msg`, it is the characters after the separator that follows the targets.
- **Selector permission**: the atom `minecraft:commands/entity_selectors`
  (`command-permissions.md`, PERM-SET-001). A source at the level `gamemasters` or higher holds
  it. The server console holds it.
- **Message content**: the text component that the command makes from the message text
  (MSG-004).
- **Outgoing message**: a message with the chat type `minecraft:msg_command_outgoing`. The
  source of the command gets it. **Incoming message**: a message with the chat type
  `minecraft:msg_command_incoming`. A target gets it. Both are technical names.
- **Chat type reference**: a reference to an entry of the synced registry `minecraft:chat_type`,
  as `command-say.md`, CMD-SAY-007, states it for `minecraft:say_command`.
- Provenance labels: `registry.md`, section 0.3. ID prefix: `MSG`. The experiments are in
  section 4. A step name in a provenance line names a step of the trace
  `tools/mcrs_minecraft_probe/traces/chat_commands.json` (experiment MSG-E1).

## 1. Scope

The scope is the scope of `command-say.md`, section 1: the server holds no verified signature
for the message. The text filter of a player is out of scope; with no filter, no message is
filtered. The team decoration of a display name is out of scope.

The sources of this document are the server console, a player, and an entity through
`execute`. A command block, a function and the remote console are out of scope.

---

## 2. Trees and parse

### MSG-001: Trees

```
msg                                              no check
└── targets   minecraft:entity, players, many    (not executable)
    └── message   minecraft:message              executable
tell                                             no check; redirect to msg
w                                                no check; redirect to msg
me                                               no check
└── action    minecraft:message                  executable
```

- **Behavior:**
  - The four root literals have no permission check. Each player gets them, also a player who is
    not an operator.
  - `tell` and `w` have no children. Each one redirects to the node `msg`. Thus `tell A hi` and
    `w A hi` run as `msg A hi`.
  - The argument `targets` has the properties of the flags `0x02`: many entities, players only
    (`argument-entity.md`, ARG-ENT-010).
- **Postconditions:** `msg`, `tell`, `w`, `targets` and `me` are not executable.

Provenance: `black_box_confirmed` (the trees of `join-chatplainprobe` and
`join-chatownerprobe`). Kind: wire. Confidence: high.

### MSG-002: Targets

- **Behavior:** the argument `targets` is a player argument (`argument-entity.md`, ARG-ENT-010
  and ARG-ENT-014):
  - A source without the selector permission cannot use a target selector. `msg @a hello`
    fails with `argument.entity.selector.not_allowed`.
  - A selector that can find an entity that is not a player fails with
    `argument.player.entities`. Example: `msg @e hello`.
  - When the search finds no player, the command fails with `argument.entity.notfound.player`.
    Examples: `msg nobody hello`, `msg @a[name=nobody] hello`.
- **Postconditions:** an error sends no message to any player.

Provenance: `source_suggested_black_box_confirmed` (`msg-plain-selector-target`,
`msg-gm-entities`, `msg-plain-unknown-target`, `msg-gm-no-match`). Kind: client agreement.
Confidence: high.

### MSG-003: The message text

- **Behavior:** the argument `message` of `msg` and the argument `action` of `me` parse as the
  argument of `say` (`command-say.md`, CMD-SAY-003 and CMD-SAY-004), with one difference:
  - When the source holds the selector permission, the parse reads the selector parts of
    CMD-SAY-004. A selector error fails the command at its position. Example:
    `msg A hi @e[type=minecraft:nope]` fails with `argument.entity.options.type.invalid`.
  - When the source does not hold the selector permission, the parse reads no selector part.
    The whole message text is a text part, and no selector error can occur. Example:
    `msg A x @e[ y` and `me x @e[ y` from a player who is not an operator succeed.
- **Edge cases:**
  - `msg A` and `me` with nothing after them fail with `command.unknown.command` at the end of
    the line.
  - A message text of 257 code units fails with `argument.message.too_long`, with the
    arguments `257` and `256`.

Provenance: `source_suggested_black_box_confirmed` (`msg-gm-selector-error`,
`msg-plain-selector-text`, `me-plain-selector-text`, `msg-plain-no-message`,
`me-plain-no-action`, `msg-plain-too-long`, `me-plain-too-long`; experiment MSG-E2: the body
content `x @e[ y` with no unsigned content). Kind: client agreement. Confidence: high.

### MSG-004: The message content

- **Behavior:** when the command runs, it makes the message content as `command-say.md`,
  CMD-SAY-005, states. A message text with no selector part gives a plain text with the message
  text.
- **Postconditions:** with the selector permission, `msg A hi @s` from player `B` gives the
  content `hi ` followed by the display name of `B`. Without the permission, it gives the plain
  text `hi @s`.

Provenance: `source_suggested_black_box_confirmed` (experiment MSG-E2: the unsigned content of
`/msg Watcher hi @s` and `/me sees @a` after `Recorder` becomes an operator, and none before).
Kind: semantic. Confidence: high.

---

## 3. Runs

### MSG-005: `msg`: the packets

- **Inputs:** the source, the targets in the order of the search, the message content.
- **Behavior:** for each target `t`, in order:
  1. The source gets the outgoing message. It has the sender name of the source
     (`command-say.md`, CMD-SAY-006). Its target name is the display name of `t`.
  2. Then `t` gets the incoming message. It has the sender name of the source and no target
     name.
- **Form of a message:**
  - In a player run (`command-say.md`, CMD-SAY-007, step 1), each message is a `player_chat`
    packet with the fields of table A of CMD-SAY-007. Only the chat type and the target name
    differ.
  - In each other run, a message to a player is a `disguised_chat` packet. It has the fields of
    table B of CMD-SAY-007, with the chat type and the target name of this rule.
  - When the source is the server console, the console prints the outgoing message as one
    line: the decoration of the chat type as plain text. With the vanilla chat type, the line
    is `You whisper to <name>: <content>`.
  - When the source is an entity that is not a player, the outgoing message goes nowhere.
- **Postconditions:**
  - `msg A hi` from `A` gives `A` two messages: first the outgoing message, then the incoming
    message.
  - `msg @a hi` from player `P` gives `P` one outgoing message for each online player, and
    one incoming message at its own place in the order.
  - The server console prints no line for a run whose source is a player or an entity.
  - The command sends no `system_chat` packet and no admin broadcast
    (`commands-packet.md`, CMDP-EXEC-004).
  - With the vanilla registry order, the chat type references are the VarInt `3` for
    `minecraft:msg_command_incoming` and `4` for `minecraft:msg_command_outgoing`.

Provenance: `source_suggested_black_box_confirmed` (experiment MSG-E2: the packets of
`/msg Watcher hello`, `/tell`, `/w`, `/msg Recorder self`, `/msg @a to all`, the console lines
and the `execute as Watcher` lines; `msg-console`: the console lines). Kind: wire for the
fields; semantic for the order. Confidence: high.

### MSG-006: `me`: the broadcast

- **Behavior:** `me` broadcasts as `say` (`command-say.md`, CMD-SAY-007), with the chat type
  `minecraft:emote_command` in place of `minecraft:say_command`. Each online player gets one
  message, the source player included. The target name is absent.
- **Postconditions:**
  - The server console prints one line for each run, as `command-say.md`, CMD-SAY-010, states.
    For `me waves` by `Steve`, the line contains `* Steve waves`.
  - The command sends no `system_chat` packet and no admin broadcast.
  - With the vanilla registry order, the chat type reference is the VarInt `2`.

Provenance: `source_suggested_black_box_confirmed` (experiment MSG-E2: `/me waves`,
`/me sees @a`, `me from console`, `execute as Watcher run me as watcher`; the server log). Kind:
wire for the fields; semantic for the console line. Confidence: high.

### MSG-007: Results

- **Behavior:**
  - A run of `msg` gives the result of the number of targets and the success flag true.
  - A run of `me` gives the result 1 and the success flag true.
- **Postconditions:**
  - A parse error prevents the run. Thus an `execute store` target keeps its value.
  - An error of MSG-002 is a failed run. Thus `execute store` writes 0 to its result targets and
    to its success targets (`command-execute.md`, CMD-EX-042).

Provenance: `black_box_confirmed` (`msg-console`: `msg @a` with four players stores 4 and 1;
`me-console`: 1 and 1). The failed run is `black_box_confirmed`: run
`tools/vanilla-server/experiments/item-console/send.sh` with a file of console lines. Set `#r`
and `#s` of the objective `o` to 7. Run
`execute store result score #r o store success score #s o run msg @a[name=nobodyprobe] hi` with
no player online. Then `#r` and `#s` are 0. Kind: semantic. Confidence: high.

---

## 4. Experiments

| Id | Steps | Observed result | Rules |
|----|-------|-----------------|-------|
| MSG-E1 | Run the probe scenario `tools/mcrs_minecraft_probe/scenarios/chat_commands.json`. It joins players at the levels `owners`, `admins` and `gamemasters`, and one player who is not an operator. The steps send the lines of the rules from these players and from the console. | The trace holds the trees, the errors and the stored results of the rules. | MSG-001 to MSG-003, MSG-005, MSG-007 |
| MSG-E2 | Run `tools/vanilla-server/experiments/say-broadcast/run.sh` with the inputs of `tools/vanilla-server/experiments/chat-commands/` (its README states the command line). Two vanilla clients join behind the tee of `tools/mcrs_minecraft_client_recorder`. The console and the client `Recorder` send the lines of `commands.txt` and `recorder.txt`. `Recorder` becomes an operator after its first lines. | The chat packets of each client are in `recorder.jsonl` and `watcher.jsonl`. A player line gives `player_chat` packets, a console line and an `execute` line give `disguised_chat` packets, with the chat types, the sender names and the target names of MSG-005 and MSG-006. | MSG-003 to MSG-006 |

---

## Intentional deviations

None.

## Unresolved

None.
