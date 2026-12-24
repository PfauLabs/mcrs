# The command protocol: behavioural specification

Version: see `assets/minecraft/version.json`.

This document states what a server and a client exchange about commands in the PLAY state. The
`commands` packet is also legal in the CONFIGURATION state (CMDP-PKT-003).
The subjects are the command tree that a player can see and the suggestions that the client
asks for. The subjects are also the command line that the client sends and the feedback that
the server returns. The document does not prescribe an architecture.

## 0. Conventions

### 0.1 Terms

- **Command tree**, **node**, **root**, **literal**, **argument**, **child**, **redirect**,
  **requirement**, **source**, **executable**, **command line**, **position**, **suggestion**,
  **error**: as `command-parser.md`, section 0.1, defines them.
- **Full tree**: the command tree that the server holds, with every node.
- **Player tree**: the projection of the full tree for one player (CMDP-TREE-001).
- **Wire node**: one entry of the `commands` packet.
- **Parser id**: the id of an argument type in the static registry
  `minecraft:command_argument_type`. It is a registry id (section 0.2).
- **Properties**: the bytes after the parser id that configure an argument type.
- **Suggestion type**: an entry of the static registry `minecraft:command_suggestion_type` on an
  argument. It tells the client where the suggestions of the argument come from (CMDP-ARG-002).
- **Restricted**: a node whose permission check is `require`, with any permission
  (`command-permissions.md`, PERM-SET-002).
- **Operator**: a player in the operator list of the server (`command-permissions.md`).
- **System message**: a `system_chat` packet with `overlay` false.

### 0.2 Wire types

VarInt, String (n), Identifier and Boolean have the forms of `login.md`, section 0.2. These
types are also used:

| Type | Form |
|------|------|
| Byte | 1 byte |
| Int | 4 bytes, two's complement, big-endian |
| Long | 8 bytes, two's complement, big-endian |
| Float | 4 bytes, IEEE 754 binary32, big-endian |
| Double | 8 bytes, IEEE 754 binary64, big-endian |
| Array of X | a VarInt count, then that number of X |
| Registry id | a VarInt: the `protocol_id` of an entry of a registry |
| Text component | the network form of a text component: one NBT tag with no name |

### 0.3 Provenance and confidence

The labels of `registry.md`, section 0.3, apply. `library_source` has the meaning of
`command-parser.md`, section 0.2. The kinds of rule are those of `README.md`, section
"Semantics, not accidents".

### 0.4 Artefacts cited

- `assets/mcrs/reports/packets.json`: packet ids.
- `assets/mcrs/reports/registries.json`: the parser ids, in the registry
  `minecraft:command_argument_type`, and the ids of the suggestion types, in the registry
  `minecraft:command_suggestion_type`.
- `commands.json`: the command report that the game writes with `--reports`. The task
  `dumpReports` of `tools/vanilla-oracle` writes it to `reports/commands.json` in its output
  directory. The repository does not store it yet (section 7).

### 0.5 ID prefixes

| Prefix | Subject |
|--------|---------|
| `CMDP-TREE` | the player tree and when it is sent |
| `CMDP-PKT` | the layout of the `commands` packet |
| `CMDP-ARG` | parser ids, properties and suggestion types |
| `CMDP-SUG` | the suggestion exchange |
| `CMDP-EXEC` | the command line from the client, and the feedback |
| `CMDP-DEV` | intentional deviations from the reference |

### 0.6 Packets

| State, direction | Name | Id |
|------------------|------|----|
| CONFIGURATION, clientbound | `commands` | 21 |
| PLAY, clientbound | `commands` | 17 |
| PLAY, clientbound | `command_suggestions` | 16 |
| PLAY, serverbound | `command_suggestion` | 15 |
| PLAY, serverbound | `chat_command` | 7 |
| PLAY, serverbound | `chat_command_signed` | 8 |

Provenance: `black_box_confirmed` (`assets/mcrs/reports/packets.json`).

---

## 1. The player tree

### CMDP-TREE-001: Projection for one player

- **Inputs:** the full tree, and the source of one player.
- **Behavior:**
  1. The player tree has a new root. The root of the full tree maps to that root.
  2. A node of the full tree is in the player tree when two conditions are true. Its
     requirement passes for the source, and its parent is in the player tree.
  3. A node of the player tree has the fields of its node in the full tree. These fields are
     the kind, the name, the argument type, the suggestion type, the command and the
     requirement.
  4. The children of a node of the player tree keep the order of the full tree.
  5. A node keeps its redirect when the target is usable by the source (`command-parser.md`,
     CMD-TREE-004). A usable target is in the player tree. The order of a visit of the tree has
     no effect on this result (CMDP-DEV-002).
- **Postconditions:** a redirect to the root always stays.
- **Edge cases:** when the target of a redirect is not usable by the source, the node has no
  redirect in the player tree. The node is executable only if it has a command. The server
  parse must not follow that redirect for that player (`command-parser.md`, CMD-TREE-004).

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: on a vanilla
server, give a player level 0 and capture `commands`. The capture has no `tp` and no `teleport`.
Give the player level 2 and capture again. The node `tp` has the redirect flag, and its target
is `teleport`.

### CMDP-TREE-002: When the server sends the tree

- **Behavior:**
  - The server sends a `commands` packet with the player tree when the player enters PLAY.
  - The server sends the player tree again when the player tree of that player changes. An
    example is a change of the permission level by `op` or `deop`.
  - The server sends the permission level of the player (`command-permissions.md`,
    PERM-LEVEL-003) at four times. These are the entry into PLAY, each respawn, each change of
    dimension and each change of the level.
- **Edge cases:** the client makes a new player object at a respawn and at a change of
  dimension. The new player object has no permissions until the client receives the level.
  Without the level, the client rejects entity selectors that start with `@`.
- **Postconditions:** the server can send the tree at other times. The order of the level and
  the tree is unspecified.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium.
Experiment: on a modified server that does not send the level after a respawn, give a player
level 2, kill the player, and respawn. Type `/tell @a hi`. The client underlines `@a` with the
key `argument.entity.selector.not_allowed`.

### CMDP-TREE-003: Node numbers

- **Inputs:** the player tree.
- **Behavior:** give each node of the player tree one number, from 0 to the count of nodes
  minus 1. Each number belongs to one node.
- **Postconditions:** the list of wire nodes is in the order of the numbers. The root index is
  the number of the root. The choice of numbers is unspecified apart from these conditions.

Provenance: `source_suggested`. Kind: wire. Confidence: medium. Experiment: with a modified
server, send the vanilla player tree with the numbers in reverse order. The client accepts the
packet, and its suggestions do not change.

### CMDP-TREE-004: The restricted flag

- **Behavior:** the server sets the flag `0x20` on each restricted node of the player tree.
- **Postconditions:** the client gives each node with the flag a requirement. Only a source
  with the client atom `minecraft:client/commands/restricted` passes that requirement. The
  source of the client for typed commands holds that atom.
- **Edge cases:** the client tests a command line that the player did not type, for example
  from a click event or a dialog:
  1. The client parses the line with its own source. When the line is not valid
     (`command-parser.md`, CMD-PARSE-007), the client asks the player to confirm it.
  2. When the line has a signable argument, the client asks the player to confirm it. The
     next test does not run.
  3. The client parses the line with a source that has no permissions. When the line is not
     valid, the client asks the player to confirm it.

The confirmation screens are internal to the client. They are not part of the behaviour of the
server.

Provenance: `source_suggested`. Kind: wire. Confidence: medium. Experiment: send a system
message with a `run_command` click event for `/gamemode creative` to an operator. A click opens
the confirmation screen with the text of `multiplayer.confirm_command.permissions_required`.

---

## 2. The `commands` packet

### CMDP-PKT-001: Layout

| Field | Type | Notes |
|-------|------|-------|
| nodes | Array of wire node | in the order of the numbers (CMDP-TREE-003) |
| root index | VarInt | the number of an entry of the kind root |

A wire node:

| Field | Type | Present when |
|-------|------|--------------|
| flags | Byte | always |
| children | Array of VarInt | always; the numbers of the children, in the order of the player tree |
| redirect | VarInt | flag `0x08` is set; the number of the target |
| name | String (32767) | the node is a literal or an argument |
| parser id | Registry id | the node is an argument |
| properties | depends on the parser id (CMDP-ARG-001) | the node is an argument |
| suggestion type | Registry id | flag `0x10` is set |
| suggestion properties | depends on the suggestion type (CMDP-ARG-002) | flag `0x10` is set |

Flags:

| Bits | Meaning |
|------|---------|
| `0x03` | node kind: 0 root, 1 literal, 2 argument; the client reads 3 as a root |
| `0x04` | executable |
| `0x08` | has a redirect |
| `0x10` | has a suggestion type; only on an argument |
| `0x20` | restricted (CMDP-TREE-004) |
| `0x40`, `0x80` | the server must write 0 |

The order of the children is part of the meaning. The client tries the argument children of a
node in that order.

Provenance: `source_suggested`. Kind: wire. Confidence: medium. Experiment: decode a captured
`commands` packet with this layout, and check that the decode ends at the last byte.

### CMDP-PKT-002: Trees that the client rejects

The client rejects the packet when one of these is true:

- When only the redirect links are followed, a chain has no end at a node without a redirect.
  An example is a node that redirects to itself.
- When only the child links are followed, they form a cycle.
- A child index or a redirect index is not less than the number of nodes.
- The root index does not point to an entry of the kind root.

A redirect to an ancestor, or to the root, is not a cycle in this sense.

The client also rejects the packet when a parser id is not in the registry
`minecraft:command_argument_type`, or when a suggestion type is not in the registry
`minecraft:command_suggestion_type`. The packet then does not decode. The client does not read
the rest of the packet.

The client checks the order of the nodes in two passes. In the first pass, a node is valid when
it has no redirect, or when the node of its redirect is already valid. In the second pass, a node is valid when all of its
children are valid. A tree that has no such order is impossible, and the client rejects it.

Provenance: `source_suggested`. Kind: wire. Confidence: medium. Experiment: send a tree whose
node 1 redirects to node 1, with a modified server. The client disconnects. Then send a node
with a parser id that is greater than the highest id of the registry. The client disconnects.

### CMDP-PKT-003: The state of the packet

- **Behavior:**
  - The packet has the same layout in the CONFIGURATION state and in the PLAY state
    (CMDP-PKT-001). Only the id differs (section 0.6).
  - A client must accept the packet in both states. The client keeps the tree that it decodes.
    A tree from the CONFIGURATION state stays in use after the change to the PLAY state, until
    a new `commands` packet replaces it.
  - The vanilla server sends the packet only in the PLAY state (CMDP-TREE-002).
- **Postconditions:** a server can send a tree before the change to the PLAY state. The tree is
  a player tree, so it must pass CMDP-TREE-001 for the player of the connection.

Provenance: `source_suggested`. Kind: wire. Confidence: medium.

---

## 3. Argument types on the wire

### CMDP-ARG-001: Parser ids and properties

The parser id of a type is its id in `assets/mcrs/reports/registries.json`, registry
`minecraft:command_argument_type`. The names of the registry have the prefix `minecraft:`. A
parser id that is not in the registry makes the packet undecodable (CMDP-PKT-002). The table
lists the types that have properties. Every other type of the registry has no properties.

| Type | Properties |
|------|------------|
| `minecraft:float` | bounds, Float |
| `minecraft:double` | bounds, Double |
| `minecraft:integer` | bounds, Int |
| `minecraft:long` | bounds, Long |
| `minecraft:time` | bounds, Int |
| `minecraft:entity` | Byte: `0x01` one target only, `0x02` players only |
| `minecraft:score_holder` | Boolean: more than one holder |
| `minecraft:vec2`, `minecraft:vec3` | Boolean: the center correction (`argument-coordinates.md`, ARG-COORD-003 and ARG-COORD-017) |
| `minecraft:resource`, `minecraft:resource_or_tag`, `minecraft:resource_selector` | Identifier: the registry |
| `minecraft:loot_table`, `minecraft:loot_predicate`, `minecraft:loot_modifier`, `minecraft:context_float_provider`, `minecraft:context_int_provider`, `minecraft:slot_source` | Registry id: an entry of the registry `minecraft:context_key_set`, the loot context of the argument |
| `minecraft:pattern` | String: the regular expression, then Boolean and, when true, a Text component: the error message |

The types `minecraft:word`, `minecraft:quoted_string` and `minecraft:greedy_string` have no
properties. They are the three string types of `command-parser.md`, CMD-ARG-003.

Bounds are a Byte of flags, then the minimum when flag `0x01` is set. The maximum follows when
flag `0x02` is set. Each bound has the type of the table. A bound is present when the argument
declares it. An absent bound has the extreme value of the type, as `command-parser.md`,
CMD-ARG-002, states. `minecraft:time` has the extreme values of Int.

The client decodes a regular expression of `minecraft:pattern` and fails when it is not valid.
The registry ids of the loot types are in `assets/mcrs/reports/registries.json`, registry
`minecraft:context_key_set`. The vanilla commands use these contexts. `execute if predicate` uses `command_predicate`. The
loot modifiers of `item` use `command_modifier`. The slot sources of `item` and `execute` use
`command_slot_source`. The loot tables of `loot` use `fishing` or `chest`. The providers of the
data and compute commands use `command_compute_default`, `command_compute_position` or
`command_compute_entity`. The loot specification, `loot.md`, LOOT-CTX-011, states the key sets.
`command-time.md`, CMD-TIME-001, lists the bounds that the `time` command sends for `time`.

Provenance: `black_box_confirmed` (`assets/mcrs/reports/registries.json`) for the ids.
`source_suggested` for the properties. Kind: wire. Confidence: medium. Experiment: decode the
`gamemode` node of a captured `commands` packet. Its `target` child has the name `minecraft:entity`
and the property byte `0x02`. Then decode the node `time set <time>`. Its properties are the
flags `0x01` and the Int `0`.

### CMDP-ARG-002: Suggestion types

The suggestion type of an argument is a Registry id of the registry
`minecraft:command_suggestion_type`. The properties of the type follow it.

| Suggestion type | Properties | Who makes the suggestions |
|-----------------|------------|---------------------------|
| `minecraft:ask_server` | none | the server, through CMDP-SUG |
| `minecraft:available_sounds` | none | the client, from the sound events that it knows |
| `minecraft:summonable_entities` | none | the client, from the entity types that `summon` can make |
| `minecraft:post_effects` | none | the client, from the post effects that it knows |
| `minecraft:literal` | Array of String | the client, from the strings of the properties |

The client suggests the strings of `minecraft:literal` with the filter of `command-parser.md`,
CMD-SUG-008, for text candidates.

The properties of `minecraft:literal` have this form:

| Field | Type | Notes |
|-------|------|-------|
| strings | Array of String (32767) | the candidates, in the order that the client keeps |

A server writes an argument with literal suggestions in this order:

1. The flags Byte has the bit `0x10`, as CMDP-PKT-001 states.
2. The suggestion type is the registry id of `minecraft:literal`. In the registry
   `minecraft:command_suggestion_type` of `assets/mcrs/reports/registries.json`, this id is 4.
3. The strings follow: a VarInt count, then each string with a VarInt length and its UTF-8 bytes.

The strings replace the suggestions that the client makes for the type of the argument. The
strings do not change how the client parses the argument. The text that a player types does not
need to be one of the strings. CMD-SUG-006 sets the order of the final list, so the order of the
strings has no effect on what the player sees. A literal suggestion has no tooltip. The server
receives no suggestion request for such an argument.

The server writes `minecraft:ask_server` on an argument whose suggestions the client cannot
make from its own data. An argument without a suggestion type gets the suggestions of its type,
which the client makes itself. The client does not decode a packet that has a suggestion type
which is not in the registry (CMDP-PKT-002).

Provenance: `source_suggested`. Kind: wire. Confidence: medium. Experiment:
find an argument with flag `0x10` in a captured `commands` packet, and read its registry id.
Then decode the node `tick rate <rate>`. Its suggestion type is `minecraft:literal`, and its
strings are the Array with the one String `20`. In the client, type `/tick rate `. The list has
`20`. Type `/tick step 1`. The list has `1t` and `1s`.

### CMDP-ARG-003: A type that the client parses differently

The client parses each argument with the type of its parser id. The server can parse an argument
with a grammar that accepts a different set of command lines. Then the client underlines command
lines that the server runs, or the reverse. A server that has an argument type with no parser id
must send a type whose grammar the client applies in the same way. `minecraft:greedy_string`,
with the suggestion type `minecraft:ask_server`, accepts every rest of a line.

Provenance: `source_suggested`. Kind: client agreement. Confidence: medium. Experiment: with a
modified server, send a root literal `x` with a child `minecraft:greedy_string`
and the suggestion type `minecraft:ask_server`. Type `/x a "b @c`. The client underlines
nothing.

---

## 4. Suggestions from the server

### CMDP-SUG-001: Request

`command_suggestion`:

| Field | Type | Notes |
|-------|------|-------|
| id | VarInt | chosen by the client |
| text | String (32500) | the command line up to the cursor of the client |

- **Behavior:**
  - The server must accept a text of 256 code units from every player.
  - The server must accept a text of 32500 code units from a player who can edit command
    blocks. That player is in creative mode and has the level `gamemasters` or higher.
  - The server can drop a request with a longer text. It then sends no reply.
  - The server answers each other request with the suggestions of its own parse at the end of
    the text (CMDP-SUG-002). CMDP-SUG-003 states when the server can drop a request.
  - The kind of the argument at the end of the text has no effect on the answer.
- **Postconditions:** the text starts with `/` when the input of the chat screen starts with
  `/`. The client keeps one request open. A new request replaces it. The client takes only a
  reply whose id equals the id of the open request.

The limits agree with the vanilla client. Its chat screen holds at most 256 code units, and
the editor of a command block holds at most 32500. The client sends a request when its parse
reaches one of these arguments:

- an argument with the suggestion type `minecraft:ask_server`;
- an argument of a registry that the client does not have;
- an argument of type `minecraft:objective`.

`client-commands.md`, section 4, states when the client sends a request, its ids, and how the
client treats a late reply.

Provenance: `source_suggested`. Kind: wire. Confidence: medium. Experiment:
with a tree that has one argument with the suggestion type `minecraft:ask_server`, type `/x a`
and capture the request. Its text is `/x a`.

### CMDP-SUG-002: Reply

- **Behavior:**
  1. If the text starts with `/`, the parse starts at position 1. Otherwise it starts at 0.
  2. Parse the text with the source of the player (`command-parser.md`, section 4).
  3. Collect the suggestions at the end of the text (`command-parser.md`, section 6).
     CMDP-SUG-003 states how long the server waits for data.
  4. Send `command_suggestions`.
- **Postconditions:**
  - All positions count from the start of the text, the `/` included.
  - The start and the length count code units (`command-parser.md`, section 0.1). The server
    converts the range of its parse from characters to code units (CMD-TEXT-001).
  - Let `n` be the number of suggestions of step 3. The reply holds at least the first
    `min(n, 1000)` suggestions, in the order of `command-parser.md`, section 6.
  - The server must limit the number of suggestions in one reply. The limit is 1000 or more.

`command_suggestions`:

| Field | Type | Notes |
|-------|------|-------|
| id | VarInt | the id of the request |
| start | VarInt | the start of the range of the list |
| length | VarInt | the end minus the start of the range |
| suggestions | Array of suggestion | |

A suggestion:

| Field | Type |
|-------|------|
| text | String (32767) |
| has tooltip | Boolean |
| tooltip | Text component, present when has tooltip is true |

When there is no suggestion, the range is unspecified and the array is empty.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: send a request
for `/gamem` as an operator on a vanilla server. The reply has the start 1 and the length 5, and
one suggestion `gamemode`. A request for `/gamemode` gets no suggestion, because the only match
equals the text (`command-parser.md`, CMD-SUG-005).

### CMDP-SUG-003: Pace and wait

- **Behavior:**
  - The server must send a reply to the latest request of a player. The only exception is a
    request with a text that is too long (CMDP-SUG-001).
  - The server can drop a request that a newer request of the same player replaces.
  - The server must limit the work on requests for each player in each tick.
  - The suggestions of an argument can need data that is not ready. The reply then waits until
    the data of all arguments of the request is ready, for a maximum of 2 seconds.
  - After 2 seconds, the server sends the suggestions that are ready. An argument whose data is
    not ready contributes no suggestions.
  - A newer request of the same player ends the wait of the older request.
  - When a player leaves the dimension during the wait, the server sends an empty reply to the
    request.
- **Postconditions:**
  - A reply to an older request is allowed. The client ignores it (CMDP-SUG-001).
  - When no suggestion is ready after 2 seconds, the reply is empty.

Provenance: `source_suggested` for the pace, `design` for the wait. Kind: semantic, with a
deviation for the wait (CMDP-DEV-005). Confidence: medium. Experiment: send three
requests in one network write, before the next tick of a vanilla server. The third request
gets a reply.

---

## 5. Command lines from the client

### CMDP-EXEC-001: `chat_command`

| Field | Type |
|-------|------|
| command | String (32767) |

The command line has no `/` at the start. The client sends `chat_command_signed` instead when the
command has a signable argument. The first commands have none. `client-chat.md`, CHAT-SEND-004,
states when the client picks each packet, and the layout of `chat_command_signed` in an unsigned
session. `client-chat.md`, CHAT-CHK-001, states the checks of `chat_command_signed` before the
run.

When the server enforces secure profiles and the parse has a signable argument, the server
does not run a `chat_command`. It sends the player the translation
`chat.disabled.invalid_command_signature` as a system message. The message argument of `ban`,
`ban-ip`, `kick`, `me`, `msg`, `say` and `teammsg` is signable. An offline server does not
enforce secure profiles, also when its secure profile setting is on. It runs a `chat_command`
with the text `say hi`, and the broadcast is `disguised_chat`.

Provenance: `source_suggested`. Kind: wire. Confidence: medium. Experiment: type `/gamemode
creative` and capture the packet. It is `chat_command` with the text `gamemode creative`. On a
server that enforces secure profiles, send `chat_command` with the text `say hi`. The reply has
the key `chat.disabled.invalid_command_signature`, and nothing is broadcast. The experiment of
`client-chat.md`, CHAT-CHK-001, shows the run of `chat_command` with `say` on an offline server
with the default secure profile setting.

### CMDP-EXEC-002: Checks before the parse

1. If a character of the command line is U+00A7, U+007F or less than U+0020, the server
   disconnects the player with `multiplayer.disconnect.illegal_characters`.
2. Otherwise the server runs the command line. The command counts against the command spam
   limit of the player. The spam limit is part of the chat specification, which does not exist
   yet.

Provenance: `source_suggested_black_box_confirmed` for step 1, `source_suggested` for step 2.
Kind: semantic. Confidence: high for step 1. Experiment: with a modified
client, send `chat_command` with the text `say a§b`. The server disconnects the client with the
key `multiplayer.disconnect.illegal_characters`. The experiment of `client-chat.md`,
CHAT-CHK-001, shows this for `chat_command` and for `chat_command_signed`.

### CMDP-EXEC-003: Feedback for an error

- **Inputs:** a command line of length `n`, and an error from `command-parser.md`,
  CMD-PARSE-007. The command line has no `/` at the start. The error has a translation key, its
  arguments, and an optional position `p`.
- **Behavior:** the server sends system messages to the player:
  1. The **failure message**. It has this text component tree:

     ```json
     {"text": "", "color": "red", "extra": [{"translate": "<key>", "with": [<arguments>]}]}
     ```

     The key `with` is absent when the error has no argument.
  2. If the error has a position, the **context message**. It has this text component tree:

     ```json
     {"text": "", "color": "red", "extra": [
       {"text": "", "color": "gray",
        "click_event": {"action": "suggest_command", "command": "/<command line>"},
        "extra": [<parts>]}
     ]}
     ```

     The value of `command` is `/` and the whole command line, with no cut. The parts are, in
     this order:
     1. The plain string `...`, only when `p` is larger than 10.
     2. The plain string of the command line from the position `max(0, p − 10)` to `p`. Thus
        this string has at most 10 characters. When `p` is 0, this part is absent.
     3. Only when `p` is less than `n`: `{"text": "<the command line from p to the end>",
        "color": "red", "underlined": true}`.
     4. `{"translate": "command.context.here", "color": "red", "italic": true}`.

     `p`, `n` and each length count characters, as `command-parser.md`, CMD-TEXT-001 and
     CMD-ERR-003, state. Thus no part holds one unit of a surrogate pair without the other unit.
     A position larger than `n` counts as `n`.
- **Postconditions:** the command does not run.
- **Edge cases:**

| Command line | `p` | Parts |
|--------------|-----|-------|
| `kick` | 4 | `"kick"`, here |
| `msg @a hello` | 4 | `"msg "`, red `@a hello`, here |
| `kick @e[type=minecraft:pig]` | 5 | `"kick "`, red `@e[type=minecraft:pig]`, here |
| `kick kpaprobe ` | 13 | `"..."`, `"k kpaprobe"`, red ` `, here |
| `msg chatgmprobe` | 15 | `"..."`, `"hatgmprobe"`, here |
| `gamemode survival @s[name="😀😀😀😀a"]x` | 34 | `"..."`, `"e=\"😀😀😀😀a\"]"`, red `x`, here |

Here "red" is part 3, and "here" is part 4.

Provenance: `black_box_confirmed` for the two trees and the rows of the table, except the rows
of `kick @e[type=minecraft:pig]` and of the 😀 line. The probe traces `kick_parse.json`
(`kick-no-target`, `kick-entities`, `kick-empty-reason`, `kick-reason-257`), `chat_commands.json`
(`msg-plain-selector-target`, `msg-plain-no-message`, `msg-gm-entities`, `msg-gm-selector-error`)
and `bans.json` (`ban_banned_player`) show them. The row of `kick @e[type=minecraft:pig]` has the
position of `argument-entity.md`, ARG-ENT-010. The step `kick-entities` shows the position 0 of
the reference (ARG-ENT-DEV-002). The
limit "larger than 10" at exactly 10 and a position larger than `n` are `source_suggested`. The
count in characters is `design`, kind deviation (CMDP-DEV-004). In the last row, each 😀 is one
character and 2 code units. Kind: wire. Confidence: high. Experiment: send `gamemode creativ` as
an operator. The failure message has the key `argument.gamemode.invalid` with the argument
`creativ`. The context message has `...` and `de creativ`, then `command.context.here`. The error
position is 16, the end of the line, so part 3 is absent.

### CMDP-EXEC-004: Feedback when a command runs

- **Inputs:** a command that runs. The receiver is the player or the console that sent the
  command line. A modifier of `execute`, such as `as`, does not change the receiver. A command
  block as the sender is out of scope of this rule.
- **Behavior:**
  - A command reports success with a message and a broadcast flag. A player receiver gets the
    message as a system message when the game rule `send_command_feedback` is true. The console
    always gets the message.
  - When the broadcast flag is set and `send_command_feedback` is true, each online operator
    that is not the receiver gets a message. It is the translation `chat.type.admin` with the
    display name of the source and the message, in gray and italic. A player that is not an
    operator gets no such message.
  - When the broadcast flag is set and the receiver is a player, the server log gets the same
    text when `log_admin_commands` is true. The value of `send_command_feedback` does not change
    this.
  - A command fails with an error with no position. The receiver gets the failure message of
    CMDP-EXEC-003, and no context message.
- **Edge cases:** the console runs `execute as @a run give A minecraft:stone 1` with the
  operators `A` and `B` and the player `C` online. `A` and `B` each get three `chat.type.admin`
  messages, with the display names of `A`, `B` and `C`. `C` gets none.

Provenance: `source_suggested_black_box_confirmed`. Kind: semantic. Confidence: high.
Experiment: run the probe scenario `tools/mcrs_minecraft_probe/scenarios/give_shared_rules.json`.
Each step has the operators `A` and `B` and the player `C` online. `A` runs `give @s` three times:
with the default game rules, with `send_command_feedback` false, and with `log_admin_commands`
false. The first and the third run give `A` the success message and give `B` the
`chat.type.admin` message, in gray and italic. The second run gives no message to `A` and `B`.
The server log has the line of the first and of the second run, and no line of the third run.
`A` runs `give @a[name=nobody] minecraft:dirt` and gets only `argument.entity.notfound.player` in
red. The console run of the edge case gives the result that it states. With
`send_command_feedback` false, the console still prints the replies of its own commands.

### CMDP-EXEC-005: Feedback for an unexpected failure

- **Behavior:** a command that fails in an unexpected way gives the receiver of CMDP-EXEC-004
  the translation `command.failed` in red. The hover text of that message is unspecified.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. An unexpected failure is a
defect of a command. No command line of normal play triggers it in the reference, so no
experiment confirms it. `command-execute.md`, CMD-EX-073, also uses this feedback for a read of
a target in another dimension.

### CMDP-EXEC-006: A command line that waits for data

- **Inputs:** a command line of a player whose command needs data that is not ready, for example
  the answer of a network service.
- **Behavior:**
  - The command line waits until the data is ready. Then the command continues.
  - The later command lines of the same player wait until this command line ends. Then they run in
    the order in which the player sent them.
  - The command lines of other players do not wait for it.
  - A load of data ends after a maximum of 30 seconds. When the data is not ready then, the command
    line fails. The player gets the failure message of CMDP-EXEC-003 and no context message. The
    text of that message is unspecified.
  - A player can have a maximum of 64 command lines that wait for an earlier line. The server does
    not run a line above this limit. That line fails with the same failure message.
  - When the player goes to another dimension, the line that waits and the later lines of that
    player fail. The player gets the same failure message for each line.
  - When the player leaves the server, these lines end with no message.
  - A command line can continue in another dimension (`/execute in`). It can then wait there. It no
    longer holds the later command lines of the player.
  - A command line of the console can wait for data. It does not hold the later command lines of the
    console.
- **Postconditions:** a command line that fails after the wait also ends. The next command line of
  the player then runs.

Provenance: `design`. Kind: deviation (CMDP-DEV-006). Confidence: high.

---

## 6. Intentional deviations

### CMDP-DEV-002: A redirect to a later node is dropped

- **Rule:** CMDP-TREE-001, behavior 5.
- **Reference:** the reference makes the player tree with a depth-first visit. A redirect
  stays only when the visit has already copied its target. A redirect to a node that the visit
  reaches later is dropped, even when the player can use that node.
- **Visible to the client:** yes. The client cannot parse past the node. No vanilla tree has
  such a redirect.
- **Test:** a redirect that the reference tree does not have, and whose target comes later in a
  depth-first visit, is this deviation.

### CMDP-DEV-003: The server parse follows a redirect to a hidden target

`command-parser.md`, CMD-DEV-004, records this deviation for CMDP-TREE-001. No vanilla tree has
such a redirect: each target has the check of the node that redirects to it, or is the root.

### CMDP-DEV-004: The context message counts characters

- **Rule:** CMDP-EXEC-003, the positions and part 2 of the context message.
- **Reference:** `p`, `n` and the cut count UTF-16 code units. Part 2 holds 10 code units, and
  the cut starts at `p − 10` also when that unit is the low surrogate of a pair. Part 2 then
  starts with an unpaired low surrogate, and the network NBT string of the message holds it. For
  `gamemode survival @s[name="😀😀😀😀a"]x`, sent by an operator, `p` is 38, and a probe client
  could not decode the string of the context message as CESU-8. The provenance is
  `source_suggested_black_box_confirmed`.
- **Reason:** `command-parser.md`, CMD-DEV-006, counts characters for every error position and
  context text. This rule uses the same count, so one error has one position. Also, a text
  component holds text, and an unpaired surrogate is not text. A client that is not the vanilla
  client can refuse such a string and lose the connection.
- **Visible to the client:** yes, only for a command line with a character outside the Basic
  Multilingual Plane before `p`. Part 2 holds 10 characters, not 10 code units, and never starts
  with an unpaired surrogate.
- **Bug reference:** none.
- **Test:** a differential test does not compare a context message of a command line with a
  character outside the Basic Multilingual Plane before `p`. The probe cannot record a message
  whose cut falls inside a surrogate pair, so no scenario has a step for it.

### CMDP-DEV-005: A suggestion reply waits for a maximum of 2 seconds

- **Rule:** CMDP-SUG-003.
- **Reference:** the reply waits until every suggestion source is complete, with no limit. A
  source that does not complete leaves the request with no reply. A newer request replaces an
  older request only before the server starts it. The server can still answer an older request
  that it started. A change of dimension does not end a request. The provenance is
  `source_suggested`.
- **Reason:** one slow source must not hide the suggestions that are ready. The data of one
  dimension is not available after the player leaves it.
- **Visible to the client:** yes, only for an argument whose data comes later. The player sees the
  list after a maximum of 2 seconds, and the list can lack the values that are not ready. The next
  change of the input sends a new request, which can give these values. In the reference, the
  list shows later or never. After a change of dimension, the client gets an empty reply and shows
  nothing for it.
- **Bug reference:** none.
- **Test:** a differential test uses only arguments whose data is ready. It does not find this
  difference.

### CMDP-DEV-006: A command line can wait for data

- **Rule:** CMDP-EXEC-006.
- **Reference:** no command line of a player waits for an earlier one. A command that needs the
  profile of an unknown player name stops the whole server until the network service answers. The
  command `fetchprofile` ends at once and gives its result later, so a later command line can run
  before that result. The provenance is `source_suggested`.
- **Reason:** a slow network service or disk must not stop the game for all players. A player
  expects that the command lines take effect in the order in which the player sent them.
  The limit of 64 lines protects the memory of the server. The console does not hold its lines,
  because an operator must be able to stop the server at any time.
- **Visible to the client:** yes. During the wait, the results of the later command lines of that
  player come later. After a maximum of 30 seconds for one load, the player gets a failure message.
  The other players see no delay, and in the reference the game can stop for them.
- **Bug reference:** none.
- **Test:** a differential test compares the order of the results only for command lines whose data
  is ready.

---

## 7. Unresolved

- The chat specification must state the command spam limit and the chat visibility rules for
  system messages.
