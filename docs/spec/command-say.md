# The `say` command

Version: see `assets/minecraft/version.json`.

This document states the command `say`: the tree, the parse of the message, the broadcast, the
result and the console output. It does not prescribe an architecture.

## 0. Conventions

- **Tree**, **literal**, **argument**, **source**, **error**: as `command-parser.md` defines them.
- **Online player**: as `command-list.md` defines it.
- **Display name**: as `command-execute.md` defines it. CMD-SAY-006 states its form for each
  kind of source.
- **Selector permission**: the atom `minecraft:commands/entity_selectors` (`command-permissions.md`,
  PERM-SET-001).
- **Message text**: the characters of the command line after `say `, to the end of the line.
- **Selector part**: a part of the message text that the parse reads as a target selector
  (CMD-SAY-004).
- **Text part**: a part of the message text between two selector parts, before the first one or
  after the last one.
- **Message content**: the text component that the command makes from the message text when it
  runs (CMD-SAY-005).
- **Broadcast**: the packets that one run of the command sends to the online players
  (CMD-SAY-007).
- **Player run**: a run of the command whose message is a message of a player (CMD-SAY-007,
  step 1).
- **Redirect to the root node**: a redirect whose target is the root of the tree
  (`command-parser.md`, CMD-TREE-004), as the `run` of `execute`.
- Provenance labels: `registry.md`, section 0.3. ID prefix: `CMD-SAY`. The experiments are in
  section 3.
- The trace `tools/mcrs_minecraft_probe/traces/say.json` is the record of experiment
  CMD-SAY-E1. A step name in a provenance line names a step of that trace.

## 1. Scope

This document states `say` when the server holds no verified signature for the message. This
is the case of each player in an unsigned session (`client-chat.md`, CHAT-SEND-004 and
CHAT-SEND-005), and of each source that is not a player. A message with a signature, the check
of a signature and the chat filter of a signed message are out of scope.

The vanilla client sends `/say hi` as `chat_command_signed` with no argument signature, because
the line has a message argument. The server runs such a line as a player run, and the broadcast
is a `player_chat` packet (CMD-SAY-007). `client-chat.md`, CHAT-CHK-001, states the checks of
the fields of `chat_command_signed` before the run.

The team decoration of a display name is out of scope. Each rule of this document applies to an
entity that is not a member of a team.

The sources of this document are the server console, a player, an entity through `execute`, and
a command block. Other sources, such as a function, a command block minecart, a sign and the
remote console, are out of scope.

---

## 2. Rules

### CMD-SAY-001: Tree

```
say                                          gamemasters; restricted
└── message      minecraft:message (33)      executable
```

- **Behavior:** the root literal `say` has the check `gamemasters` (`command-permissions.md`,
  PERM-CMD-001). The literal is not executable. The child `message` has the parser
  `minecraft:message`, with no properties and no custom suggestions.
- **Postconditions:** on the wire the literal has the flags `0x21` and the argument has the
  flags `0x06` (`commands-packet.md`).

Provenance: `black_box_confirmed` (`join-gamemaster`: the tree of a player at level
`gamemasters`; `assets/mcrs/reports/registries.json`: the parser id). Kind: wire. Confidence:
high.

### CMD-SAY-002: Permission

- **Behavior:** a player below the level `gamemasters` gets a tree with no `say` subtree. When
  such a player sends `say hi`, the server sends the error `command.unknown.command`. The
  context of the error starts at position 0 (`commands-packet.md`, CMDP-EXEC-003).
- **Postconditions:** the command does not run, and no broadcast occurs.

Provenance: `black_box_confirmed` (`join-moderator`: the tree of a player at level
`moderators`; `player-denied` and `moderator-denied`: the replies). Kind: wire, client
agreement. Confidence: high.

### CMD-SAY-003: The message text

- **Behavior:** the argument `message` takes the message text, spaces included.
  1. If the line is `say` with nothing after it, the parse fails with
     `command.unknown.command`. The error position is the end of the line.
  2. If the message text is empty, the parse fails with `command.unknown.argument`. The error
     position is 3, before the separator after `say`.
  3. Let `n` be the length of the message text in UTF-16 code units. If `n` is larger than 256,
     the parse fails with `argument.message.too_long`, with the arguments `n` and `256`. This
     error has no position, so the player gets one `system_chat` packet and no context.
  4. Otherwise the parse reads the selector parts (CMD-SAY-004).
- **Edge cases:**
  - A character outside the Basic Multilingual Plane counts as two code units. A text of 128
    such characters is accepted, and 129 such characters give `n` = 258.
  - A character that needs two bytes in UTF-8 counts as one code unit. A text of 256 `é` is
    accepted.
  - The characters that `commands-packet.md`, CMDP-EXEC-002, forbids never reach the parse.

Provenance: `black_box_confirmed` (`no-message`, `only-space`, `length-256`, `length-257`,
`length-256-two-byte`, `length-256-surrogates`, `length-258-surrogates`). Kind: client
agreement. Confidence: high.

### CMD-SAY-004: Selector parts

- **Behavior:** the parse reads the message text from left to right:
  1. A character other than `@` belongs to a text part. Go to the next character.
  2. At a `@`, parse a target selector with the grammar of `argument-entity.md`, ARG-ENT-002
     and ARG-ENT-004.
  3. If that parse fails with `argument.entity.selector.missing` or
     `argument.entity.selector.unknown`, the `@` belongs to a text part. Go to the character
     after the `@`.
  4. If that parse fails with another error, the command fails with that error at its position
     (`commands-packet.md`, CMDP-EXEC-003).
  5. If that parse succeeds, the selector is a selector part. Go to the character after it.
- **Edge cases:**
  - A selector part can start inside a word. In `mail@example.com`, `@e` is a selector part,
    and `mail` and `xample.com` are text parts.
  - `a @x b` and `a @` have no selector part.
  - `a @e[ b` fails with `argument.entity.options.unknown` and the argument `b`.
    `@e[type=minecraft:nope]` fails with `argument.entity.options.type.invalid`.
    `@e[limit=0]` fails with `argument.entity.options.limit.toosmall`.
- **Postconditions:** each source that passes the check of CMD-SAY-001 holds the selector
  permission (PERM-SET-001). Thus this rule applies to each run of `say`.

Provenance: `source_suggested_black_box_confirmed` (`selector-unterminated`,
`selector-bad-type`, `selector-limit-zero`, `selector-unknown-type`, `selector-missing-type`,
`selector-in-word`, `selector-players`; experiment CMD-SAY-E2 for the message content). Kind:
client agreement. Confidence: high.

### CMD-SAY-005: The message content

- **Behavior:** when the command runs, it makes the message content from the parts in order:
  - A text part gives a plain text with no style.
  - A selector part finds its entities for the source (`argument-entity.md`, ARG-ENT-013). It
    gives the display names of the entities in the order of the search:
    - with no entity: an empty text;
    - with one entity: the display name of that entity;
    - with two or more entities: an empty text whose children are the display names. Between
      two display names, the text `, ` in the colour `gray` is a child.
- **Postconditions:**
  - With no selector part, the message content is the plain text of the message text.
  - The search of a selector part does not fail. With no entity, the command still runs.
  - The visible text is the concatenation of the parts. For example, `say a @e[type=pig] b`
    with four pigs and one pig with the custom name `Piggy` shows `a Pig, Pig, Pig, Pig, Piggy b`.
- **Edge cases:** the vanilla server makes a text whose content is the first text part. Its
  children are the other parts in order. Another arrangement of text nodes is allowed when the
  visible text, the styles and the events are the same.

Provenance: `source_suggested_black_box_confirmed` (experiment CMD-SAY-E2; `selector-no-match`
and the server log of experiment CMD-SAY-E1, which the trace does not hold). Kind: semantic. Confidence: high.

### CMD-SAY-006: The display name of an entity and of a source

- **Behavior:** the display name has this form:

| Source or entity | Display name |
|------------------|--------------|
| the server console | the plain text `Server` |
| a player | a text with the profile name, the click event `suggest_command` with `/tell <name> ` (one space at the end), the hover event `show_entity` (type `minecraft:player`, the UUID, the profile name as a plain text name) and the insertion of the profile name |
| a mob with no custom name | the form of `entity-tracking.md`, TRK-SUM-004 |
| an entity with a custom name | the custom name, with the hover event `show_entity` (type, UUID, the custom name) and the insertion of the UUID in its text form with hyphens |
| a command block | its custom name as a plain text, or the plain text `@` when it has no custom name |

- **Postconditions:** a modifier of `execute` that changes the entity of the source also
  changes the display name (`command-execute.md`, CMD-EX-010). Thus `execute as <player> run
  say hi` from the console has the display name of the player.

Provenance: `source_suggested_black_box_confirmed` (experiment CMD-SAY-E2). Kind: semantic.
Confidence: high.

### CMD-SAY-007: The broadcast

- **Inputs:** the run of the command, and the packet that brought its command line.
- **Behavior:**
  1. A run is a player run when both of these conditions are true:
     - A player sent the command line in a `chat_command_signed` packet, and the packet
       passed the checks of `client-chat.md`, CHAT-CHK-001. In the scope of this document,
       an argument signature in the packet does not change the broadcast.
     - The `message` argument is in the part of the line before the first redirect to the root
       node.
  2. A player run sends one `player_chat` (`67`) packet to each online player, with the fields
     of table A (`client-chat.md`, CHAT-RECV-002).
  3. Each other run sends one `disguised_chat` (`34`) packet to each online player, with the
     fields of table B.

Table A, `player_chat`:

| Field | Value |
|-------|-------|
| global index | the number of `player_chat` packets that the server sent earlier on that connection |
| sender | the UUID of the player |
| index | 0 |
| signature | absent |
| body: content | the message text |
| body: timestamp | the time of the run, in milliseconds since 1970-01-01T00:00:00Z |
| body: salt | 0 |
| body: last seen | empty |
| unsigned content | the message content (CMD-SAY-005), or absent when the message content is equal to a plain text with the message text |
| filter type | 0, pass through |
| chat type | the chat type `minecraft:say_command`, as a reference to its entry in the synced registry |
| sender name | the display name of the source (CMD-SAY-006) |
| target name | absent |

Table B, `disguised_chat`:

| Field | Value |
|-------|-------|
| message | the message content (CMD-SAY-005) |
| chat type | the chat type `minecraft:say_command`, as a reference to its entry in the synced registry |
| sender name | the display name of the source (CMD-SAY-006) |
| target name | absent |

- **Postconditions:**
  - `say hi` from a player in a `chat_command_signed` packet is a player run. A line in a
    `chat_command` packet, `execute as <player> run say hi` in either packet, and each source
    that is not a player give no player run.
  - The vanilla client shows the decoration of the chat type (`client-chat.md`,
    CHAT-RECV-003 and CHAT-RECV-004). The vanilla chat type gives `chat.type.announcement`,
    so `say hi` from the console shows `[Server] hi`.
  - The vanilla client gives the message of a player run the tag "not secure", and does not
    show it when the option "Only Show Secure Chat" is on (`client-chat.md`, CHAT-RECV-002).
  - A data pack that changes `minecraft:say_command` changes the shown text with no change to
    this rule.
  - The source player gets the broadcast as each other online player does.
  - With the vanilla registry order, the reference is the VarInt `5`: the registry id `4`,
    plus one.
- **Edge cases:**
  - `execute as @e[type=pig] run say hi` with five pigs gives five broadcasts, one for each
    source, each with the display name of its pig.
  - A player whose chat option is not "Shown" drops the message on arrival (`client-chat.md`,
    CHAT-OPT-002). Whether the server sends the packet to that player is unspecified.

Provenance: `source_suggested_black_box_confirmed` (experiment CMD-SAY-E2; for an entry in the
packet, the experiment of `client-chat.md`, CHAT-CHK-001). Kind: wire for the
tables; semantic for step 1 and the postconditions; unspecified for the value of the timestamp
and for the chat option. Confidence: high.

### CMD-SAY-008: No feedback

- **Behavior:** the command sends no success message. The source gets no `system_chat`
  packet, and no operator gets `chat.type.admin` (`commands-packet.md`, CMDP-EXEC-004).
- **Postconditions:** the broadcast is the only message of a successful run.

Provenance: `black_box_confirmed` (`gamemaster-plain`: no reply; `console-say`: the player at
level `gamemasters` gets no `chat.type.admin`; experiment CMD-SAY-E2: no `system_chat` packet
for each run). Kind: semantic. Confidence: high.

### CMD-SAY-009: Result

- **Behavior:** a run of the command gives the result 1 and the success flag true.
- **Edge cases:** a selector part with no entity does not change the result.
- **Postconditions:** a parse error prevents the run, so an `execute store` target keeps its
  value.

Provenance: `black_box_confirmed` (`result-console`, `result-selector-no-match`,
`result-parse-error`). Kind: semantic. Confidence: high.

### CMD-SAY-010: Console output

- **Behavior:** for each broadcast, the server console gets one line. The line contains the
  decoration of the chat type with the sender name and the message content, as plain text. For
  `say hi` from the console, the line contains `[Server] hi`. For a player run of `say hi` by
  `Steve`, the line contains `[Steve] hi`.
- **Postconditions:** the console gets no other line for a successful run.
- **Edge cases:** the form of the line around that text is unspecified. The vanilla server adds
  a tag that marks the message as not signed.

Provenance: `black_box_confirmed` (the server log of experiments CMD-SAY-E1 and CMD-SAY-E2; the
trace of CMD-SAY-E1 does not hold the log).
Kind: semantic; unspecified for the form of the line. Confidence: high.

---

## 3. Experiments

Each experiment runs on the vanilla dedicated server of the game version of this document, in
offline mode.

| Id | Steps | Observed result | Rules |
|----|-------|-----------------|-------|
| CMD-SAY-E1 | Run the probe scenario `tools/mcrs_minecraft_probe/scenarios/say.json`. It joins one player at level `gamemasters`, one at level `moderators` and one player who is not an operator. The steps send the command lines of the rules from the players and from the console. | The trace `tools/mcrs_minecraft_probe/traces/say.json` has the trees, the replies and the stored results of the rules. No player gets a `system_chat` packet for a `say` that runs. The server log has one line for each run, for example `[Not Secure] [saygmprobe] x  y` for `say x @e[type=minecraft:warden] y`. | CMD-SAY-001 to CMD-SAY-005, CMD-SAY-008 to CMD-SAY-010 |
| CMD-SAY-E2 | Run `tools/vanilla-server/experiments/say-broadcast/run.sh <dir>`. The script starts the server with `enable-command-block=true` on a flat world, with one tee of `tools/mcrs_minecraft_client_recorder` for each client. It joins the vanilla client of `tools/vanilla-client` as `Watcher` with `watcher.txt`, then as `Recorder` with `recorder.txt`. The console runs `commands.txt`: `say hi`, `say ` (one space), `execute as Recorder run say from player`, a summon of four pigs, a pig with the custom name `Piggy` and a cow, `say a @e[type=minecraft:pig] b`, `say all @e[type=!minecraft:player] end`, `say none @e[type=minecraft:warden] end`, `say @a`, `say mail@example.com`, `say a @x @ b` and `execute as @e[type=minecraft:pig] run say from pig`. It powers a command block with `say from block`, and a command block with the custom name `Gate` and `say named block`. Then the client `Recorder` sends `/say from client`, `/say a @e[type=minecraft:pig] b`, `/say mail@example.com`, `/say @a` and `/execute as @e[type=minecraft:pig,name=Piggy] run say pig via client`. The script decodes the chat packets of the two captures with `decode.py`. | Each client gets the same broadcasts. Each run of the console, of an entity and of a command block gives one `disguised_chat` packet and no `system_chat` packet. `say ` gives no packet. The chat type is the VarInt `5`, `minecraft:say_command` in the synced registry. The target name is absent. The sender names are `Server`, the text of the player with its events, the display name of each of the five pigs, `@` and `Gate`. The message content has the parts of CMD-SAY-005. The client `Recorder` sends the four `/say` lines as `chat_command_signed` with no argument signature, and the `execute` line as `chat_command`. Each of the four `/say` lines gives one `player_chat` packet to each client, also to `Recorder`. The packet has the UUID of `Recorder`, the index 0, no signature, the salt 0, no last seen message, the filter type 0, the chat type `5`, the sender name of `Recorder` and no target name. The global index is 0 to 3 on each connection. The body content is the message text. The unsigned content is absent for `from client`, and is the message content for the other three lines. The `execute` line gives one `disguised_chat` packet with the sender name `Piggy`. The server log has `[Not Secure] [Server] a Pig, Pig, Pig, Pig, Piggy b`, `[Not Secure] [Gate] named block`, `[Not Secure] [Recorder] from client` and `[Not Secure] [Recorder] a Pig, Pig, Pig, Pig, Piggy b`. The client log shows `[Server] hi` with the tag `System`, and `[Recorder] from client` with the tag `Not Secure`. | CMD-SAY-004 to CMD-SAY-008, CMD-SAY-010 |

---

## Intentional deviations

None.

## Unresolved

None.
