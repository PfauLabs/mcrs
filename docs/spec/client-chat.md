# The client chat: behavioural specification

| Field | Value |
|-------|-------|
| Version | see `assets/minecraft/version.json` |

This document states what the vanilla client does to let a player type chat and commands and
to show received messages. The subjects are the chat screen, the input box, the history, the
packets that the client sends, the chat log, the overlay message and the options that change
them. It also states the checks that the server applies to a received `chat`,
`chat_command_signed`, `chat_ack` and `chat_session_update`, and the global index of
`player_chat`. It states the chat session, the signature of a message and the signature cache on
the two sides. `client-commands.md` states the parse of a command input, the suggestions, and the
error and usage lines.

## 0. Conventions

### 0.1 Terms

- **GUI unit**: one pixel of the GUI at the current GUI scale. All sizes in this document are
  in GUI units.
- **W**, **H**: the width and the height of the GUI, in GUI units. The origin is the top left
  corner, and y increases downwards.
- **Tick**: one client tick. When the tick rate `r` of the server is 20 or more, a tick is 50 ms
  of wall time. When `r` is below 20, a tick is `1000 / r` ms. While the world is frozen and no
  step runs, a tick is 50 ms (`command-tick.md`). A tick also runs while the game is paused. The
  pause does not change the length of a tick: at the tick rate 10, a tick of the pause is 100 ms.
- **Local world**: as `client-menu.md`, section 0.1, defines it.
- **Paused**: the game is paused while all of these conditions are true:
  - the client runs a local world;
  - the world is not open to LAN;
  - the current screen pauses the game, or the reload overlay shows (`client-list.md`,
    section 0.1).
- **Screen that pauses**: the pause screen, the pause screen with no menu (`client-menu.md`,
  section 0.1) and the options screens pause the game. The chat screen, the container screens,
  the sign and lectern screens, the death screen and the game mode switcher do not pause it.
- **GUI tick**: a counter of the client. It adds 1 in each tick while the game is not paused.
  Only the difference of two values has a meaning. It is not the wall clock.
- **Chat screen**: the screen with the input box at the bottom and the chat log above it.
- **Input box**: the one-line text field of the chat screen.
- **Input**: the text in the input box.
- **Caret**: the position in the input where the next typed character goes, counted in
  characters.
- **Character**, **code unit**: as `command-parser.md`, section 0.1, defines them.
- **Command input**, **client parse**, **hint line**, **suggestion list**: as
  `client-commands.md`, section 0.1, defines them.
- **Draft**: an input that the client keeps after the chat screen closes without a send.
- **History**: the list of earlier inputs that Up and Down recall.
- **Message**: one entry of the chat log, with its text component, its source, its tag and the
  GUI tick when it arrived.
- **Line**: one row of a message after the wrap to the chat width.
- **Chat log**: the messages and lines that the client keeps.
- **Tag**: a mark on a message, with an indicator colour, an optional icon and a tooltip
  (CHAT-LOG-005).
- **Overlay message**: the one text that shows above the hotbar, also called the action bar.
- **Open**, **closed**: the chat is open while the chat screen is the current screen.
  Otherwise it is closed.
- **Profile key**: the RSA public key of a player, its expiry and its key signature. The profile
  key pair adds the private key. The Minecraft services make the pair (CHAT-SES-004).
- **Services key**: a public key of the Minecraft services that checks the key signature of a
  profile key (CHAT-SES-004).
- **Chat session**: a session id and a profile key (CHAT-SES-001).
- **Unsigned session**: a play phase in which the client has no chat session of its own
  (CHAT-SES-003). An offline server always gives an unsigned session.
- **Signed session**: a play phase in which the client has a chat session of its own.
- **Enforces secure chat**: the server enforces secure chat when the property
  `enforce-secure-profile` is true, the property `online-mode` is true, and the server has a
  services key. The default of `enforce-secure-profile` is true. The last Boolean of the `login`
  packet carries the result.
- **Client enforces secure chat**: the last Boolean of `login` is true, and the client has a
  services key.
- **Message argument**: an argument of a command line with the parser `minecraft:message`, when
  the parse gives it a value before the first redirect to the root node (`command-parser.md`,
  CMD-TREE-004). In `say hi`, `message` is a message argument. In `execute as @s run say hi`,
  no argument is a message argument, because `run` redirects to the root node.
- **HUD**: as `client-hotbar.md`, section 0.1, defines it.
- **Hidden HUD**: as `client-health-hud.md`, section 0.1, defines it.
- **Level loading screen**: as `client-title-screen.md`, section 0.1, defines it.

### 0.2 Provenance and confidence

The labels of `registry.md`, section 0.3, apply. The kinds of rule are those of `README.md`,
section "Semantics, not accidents".

### 0.3 Colours and text

A colour is a 32-bit ARGB value in hexadecimal. The font has a line height of 9 GUI units. GUI
text draws with a drop shadow unless a rule says otherwise. The width of a text is the font
width in GUI units (`client-font.md`, FONT-WID-001). The wrap
of a text component does not have a specification yet (section 7).

### 0.4 Wire types

The wire types of `commands-packet.md`, section 0.2, apply. These types are also used:

| Type | Form |
|------|------|
| UUID | 16 bytes, big-endian |
| Signature | 256 bytes |
| Optional X | a Boolean; X follows when it is true |
| Byte Array (n) | as `login.md`, section 0.2, states it |
| Chat type | a VarInt `v`. When `v` > 0, the entry `v − 1` of the synced registry `minecraft:chat_type`. When `v` = 0, an inline chat type follows |

### 0.5 Packets

| State, direction | Name | Id |
|------------------|------|----|
| PLAY, serverbound | `chat` | 9 |
| PLAY, serverbound | `chat_command` | 7 |
| PLAY, serverbound | `chat_command_signed` | 8 |
| PLAY, serverbound | `chat_ack` | 6 |
| PLAY, serverbound | `chat_session_update` | 10 |
| PLAY, clientbound | `system_chat` | 125 |
| PLAY, clientbound | `player_chat` | 67 |
| PLAY, clientbound | `disguised_chat` | 34 |
| PLAY, clientbound | `delete_chat` | 32 |
| PLAY, clientbound | `player_info_update` | 72 |
| PLAY, clientbound | `set_action_bar_text` | 90 |
| PLAY, clientbound | `custom_chat_completions` | 24 |

Provenance: `black_box_confirmed` (`assets/mcrs/reports/packets.json`).

### 0.6 ID prefixes

| Prefix | Subject |
|--------|---------|
| `CHAT-OPEN` | how the chat screen opens and closes, and drafts |
| `CHAT-BOX` | the input box |
| `CHAT-HIST` | the history |
| `CHAT-KEY` | keys and the mouse wheel in the chat screen |
| `CHAT-SEND` | the text that the client sends, and the packet that carries it |
| `CHAT-SES` | the chat session: its wire form, its start, its keys, its update and its relay |
| `CHAT-CHK` | the checks of the server on a received chat or command packet |
| `CHAT-RECV` | received packets that add a message or an overlay message |
| `CHAT-LOG` | the chat log, its layout, fade and scroll |
| `CHAT-OPT` | options that change the chat |
| `CHAT-TIP` | tooltips of the chat screen |
| `CHAT-DEV` | intentional deviations |

## 1. The chat screen

### CHAT-OPEN-001: Keys that open the chat screen

- **Behavior:** the client tests these keys each tick, only when no screen and no overlay
  screen is open:

| Key binding | Translation key | Default key | Initial input |
|-------------|-----------------|-------------|---------------|
| Open Chat | `key.chat` | the key at the position of `T` | the draft, or the empty text |
| Open Command | `key.command` | the key at the position of `/` | the draft if it is a command input, or `/` |

  - A key binding names a physical key position, not a character.
  - "Open Chat" restores each draft. "Open Command" restores only a draft that starts with
    `/`.
  - A restored draft shows in gray italic. The first change of the input ends the draft
    style. If the first key is Backspace, it clears the full input.
- **Postconditions:** the character of the key that opens the screen is not typed into the
  input. The caret is at the end of the initial input.
- **Edge cases:** the chat screen opens also when the chat visibility hides the chat
  (CHAT-OPT-002).

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: on a keyboard
with the AZERTY layout, press the key that types `t` on a QWERTY keyboard. The chat screen
opens.

### CHAT-OPEN-002: Drafts

- **Behavior:** when the chat screen closes:
  1. Reset the scroll of the chat log to 0.
  2. If the input is blank, discard the draft.
  3. Else, if the screen closed after a send, discard the draft.
  4. Else, if the player closed the screen with Escape, keep the input as the draft only when
     the option "Save Unsent Chats" is on. Otherwise discard the draft.
  5. Else the screen closed for another reason, for example another screen opened. Keep the
     input as the draft.
- **Postconditions:** the client keeps at most one draft. The draft remembers if it is a
  command input.
- **Edge cases:** a disconnect and a new configuration phase close the screen for another
  reason (step 5). The client keeps the draft, and the chat screen on the next server opens
  with it. A disconnect removes the sent chat text from the history (CHAT-HIST-001), but it
  does not discard the draft.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: type `abc`,
press Escape, and press `T`. The input is empty. Turn on "Save Unsent Chats" and do it again.
The input is `abc` in gray italic.

### CHAT-BOX-001: The input box

- **Behavior:** the input box is an edit box (`client-edit-box.md`, EDIT-OPT-002). The caret is
  the cursor of the edit box. These parts are specific to the chat:
  - The maximum length is 256 characters (CHAT-DEV-002).
  - The box rectangle has the left edge 4, the top `H − 12`, the width `W − 4` and the height
    12. It has no border. The text starts at x = 4 and y = `H − 12`.
  - Before the box, the screen fills the rectangle from (2, `H − 14`) to (`W − 2`, `H − 2`).
    The fill is `80000000`, or CHAT-OPT-001 "Text Background" gives another fill.
  - The text colour is `FFE0E0E0`, the default of `client-edit-box.md`, EDIT-OPT-001.
    `client-commands.md`, CCMD-HL-001, colours a command input.
- **Rules of the edit box:** `client-edit-box.md` states the rest of the behaviour:
  - the refused characters, and a paste that contains them (EDIT-LEN-001);
  - the cut of a paste or a typed text at the maximum length (EDIT-LEN-002), with characters in
    place of code units;
  - the form and the blink of the caret (EDIT-CUR-001, EDIT-CUR-002);
  - the part of the input that the box shows (EDIT-SCROLL-001, EDIT-DRAW-003).
- **Postconditions:** the input never holds a character that the server rejects
  (`commands-packet.md`, CMDP-EXEC-002).

Provenance: `source_suggested`. Kind: layout for the rectangles and colours, semantic for the
rest. Confidence: medium. Experiment: paste a text of 300 `a` into the input box. The input has
256 characters.

### CHAT-BOX-002: Edit keys

The input box has the edit keys of the edit box. `client-edit-box.md`, EDIT-KEY-001, states the
keys, and EDIT-KEY-002 states the word positions. CHAT-KEY-001 states the keys that the chat
screen uses before the box.

Provenance: `source_suggested`. Kind: semantic. Confidence: low. Experiment: type `a b`, press
Ctrl+Backspace. The input is `a `.

### CHAT-HIST-001: The history

- **Behavior:**
  - The history holds at most 100 inputs. The oldest input goes first when the history is
    full.
  - A send adds the normalized text of CHAT-SEND-001 to the end of the history. The client
    does not add a text that equals the last entry.
  - The client also keeps a command history of at most 50 command inputs, with the `/`. The
    client writes it to the file `command_history.txt` in the game directory, in UTF-8, one
    input on each line. A command input that equals the last command is not added.
  - When the client starts, and after a disconnect, the history holds the command history.
- **Postconditions:** chat text that the player sent is lost at a disconnect. Commands stay.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: send `hi` and
`/help`, disconnect, join again, and press Up. The input is `/help`. Press Up again. The input
does not change.

### CHAT-HIST-002: Navigation

- **Behavior:**
  1. When the chat screen opens, the history position `p` is the size of the history.
     Position `size` is the line that the player types.
  2. Up adds −1 to `p`, and Down adds 1. Clamp `p` to `[0, size]`. If `p` does not change,
     nothing happens.
  3. When `p` leaves position `size`, the client saves the input.
  4. When `p` comes back to `size`, the input becomes the saved input.
  5. At another position, the input becomes the history entry at `p`.
  6. After a recall, `client-commands.md`, CCMD-LIST-001, does not show the suggestion list
     automatically.
- **Postconditions:** the caret is at the end of the new input. Up and Down recall the history
  only when the suggestion list is hidden (`client-commands.md`, CCMD-LIST-004).

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: send `a` and
`b`. Open the chat, type `c`, press Up twice, then Down twice. The input is `b`, `a`, `b`, then
`c`.

### CHAT-KEY-001: Keys and the mouse in the chat screen

- **Behavior:** the screen handles a key in this order. The first step that uses the key
  is the last step.
  1. The suggestion list (`client-commands.md`, CCMD-LIST-004).
  2. Backspace on a draft clears the input (CHAT-OPEN-001).
  3. Escape closes the chat screen. The input box handles its edit keys (CHAT-BOX-002).
  4. Enter or keypad Enter sends the input (CHAT-SEND-002).
  5. Page Up scrolls the chat log up by `perPage − 1` lines. Page Down scrolls it down by
     `perPage − 1` lines (CHAT-LOG-004).
  6. Up and Down move in the history (CHAT-HIST-002).
- **Mouse wheel:**
  1. Clamp the wheel step to `[−1, 1]`.
  2. If the mouse is over the suggestion list, scroll the list (`client-commands.md`,
     CCMD-LIST-006).
  3. Otherwise scroll the chat log by the step times 7 lines. With Shift, scroll by the step.
     Upwards is positive.
- **Mouse click:** a left click goes to the suggestion list first, then to the chat log
  (CHAT-LOG-006), then to the input box.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: with 40 lines in
the chat log, open the chat and press Page Up. The log moves by 19 lines.

---

## 2. Send

### CHAT-SEND-001: Normalization

- **Inputs:** the input.
- **Behavior:**
  1. Remove each character up to U+0020 at the start and at the end.
  2. Replace U+00A0 with U+0020.
  3. Replace each run of whitespace characters with one U+0020. A whitespace character is a
     character in the set of `command-parser.md`, CMD-TEXT-002. Remove a run at the start or
     at the end.
  4. If the result is longer than 256 characters, keep the first 256.
- **Postconditions:** the result has no whitespace at the ends and no two adjacent spaces.
  A U+00A0 next to a space stays as a second space.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: type `  a   b  `
and press Enter. Capture the `chat` packet. Its text is `a b`.

### CHAT-SEND-002: Enter

- **Behavior:** when the player presses Enter or keypad Enter, and the suggestion list does not
  use the key:
  1. If the input is blocked (CHAT-OPT-002), do nothing. The screen stays open.
  2. Normalize the input (CHAT-SEND-001). If the result is empty, send nothing and go to
     step 7.
  3. If the result does not start with `/` and has more than 256 code units, do nothing. The
     screen stays open (CHAT-DEV-002).
  4. Add the result to the history (CHAT-HIST-001).
  5. If the result starts with `/`, the command line is the result without the first `/`.
     Send it as CHAT-SEND-004 states.
  6. Otherwise send the result in a `chat` packet (CHAT-SEND-003).
  7. Close the chat screen.
- **Postconditions:**
  - The client sends a command line also when the client parse fails or does not end at an
    executable node.
  - The input `/` sends a `chat_command` with the empty command line.
- **Edge cases:** a draft that the player did not edit is sent as it is.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: type `/` and
press Enter. Capture a `chat_command` with the empty text.

### CHAT-SEND-003: `chat` in an unsigned session

| Field | Type | Value in an unsigned session |
|-------|------|------------------------------|
| message | String (256) | the normalized text |
| timestamp | Long | the current time, in milliseconds since 1970-01-01T00:00:00Z |
| salt | Long | a random value |
| signature | Optional Signature | absent |
| offset | VarInt | CHAT-SEND-005 |
| acknowledged | 3 bytes | a bit set of 20 bits, CHAT-SEND-005 |
| checksum | Byte | CHAT-SEND-005 |

Provenance: `source_suggested_black_box_confirmed`. Kind: wire. Confidence: high. Experiment:
on an offline server, send `hi`. Decode the packet. The signature flag is false. The experiment of CHAT-CHK-001
shows this for the vanilla client `ChatChecker`.

### CHAT-SEND-004: Choice of the command packet

- **Inputs:** the command line `L` of CHAT-SEND-002, step 5.
- **Behavior:**
  1. Parse `L` against the client tree with the client source, from position 0
     (`client-commands.md`, CCMD-TREE-001).
  2. If `L` has no message argument, send `chat_command` with `L` (`commands-packet.md`,
     CMDP-EXEC-001).
  3. Otherwise send `chat_command_signed`:

| Field | Type | Value in an unsigned session |
|-------|------|------------------------------|
| command | String (32767) | `L` |
| timestamp | Long | the current time, in milliseconds since 1970-01-01T00:00:00Z |
| salt | Long | a random value |
| argument signatures | Array of entry, at most 8 | empty |
| offset | VarInt | CHAT-SEND-005 |
| acknowledged | 3 bytes | CHAT-SEND-005 |
| checksum | Byte | CHAT-SEND-005 |

  An entry is a String (16) with the name of the argument, then a Signature. In a signed
  session, each message argument has one entry. In an unsigned session the array is empty.
- **Postconditions:**
  - In an unsigned session, `/say hi`, `/me hi` and `/msg Steve hi` arrive as
    `chat_command_signed` with no entry.
  - `/execute as @s run say hi` arrives as `chat_command`.
  - The packet decides the broadcast of `say` on the server. `command-say.md`, CMD-SAY-007,
    states it for each of the two packets.

Provenance: `source_suggested_black_box_confirmed`. Kind: wire. Confidence: high. Experiment:
on an offline server, send `/say hi`. Capture a `chat_command_signed` with the command `say hi`
and an empty array. The experiment CMD-SAY-E2 of `command-say.md` shows this for `/say` and shows
`chat_command` for `/execute … run say`. The experiment of CHAT-CHK-001 shows the empty array
for `/say from vanilla`, `/me waves` and `/msg ChatChecker hello`, and `chat_command` for
`/execute as @s run say via execute`.

### CHAT-SEND-005: Last seen messages in an unsigned session

- **Behavior:**
  - The client tracks only `player_chat` packets that have a signature (CHAT-SEND-006). While the
    client tracked no packet in the play phase, each send carries:
    - `offset` = 0;
    - `acknowledged` = three zero bytes;
    - `checksum` = 1.
  - The client sends no `chat_ack` while it tracked no packet.
  - The client sends no `chat_session_update` in an unsigned session.
  - An unsigned session does not stop the tracking. A client with no chat session also tracks the
    signed messages of other players, and it sends `chat_ack`.
- **Postconditions:** the checksum 1 is the checksum of an empty list of last seen messages.

Provenance: `source_suggested_black_box_confirmed`. Kind: wire. Confidence: high. Experiment:
on an offline server, send `hi` twice. Both packets end with the bytes `00 00 00 00 01`. In the
experiment of CHAT-CHK-001, the vanilla client gets `player_chat` packets with no signature. Its
`chat` and its three `chat_command_signed` packets end with `00 00 00 00 01`, and it sends no
`chat_ack` and no `chat_session_update`. The tracking in an unsigned session is `source_suggested`.

### CHAT-SEND-006: Signatures and last seen messages in a send

- **Observer:** the vanilla server, which applies CHAT-CHK-002 and CHAT-CHK-004.
- **State:** the client keeps a window of 20 entries and a count of new entries. At each `login`,
  all entries are empty and the count is 0. An entry is empty, pending or acknowledged.
- **Track:** the client processes each `player_chat` that has a signature in one of these ways:
  - The message shows in the chat log: the client adds a pending entry with the signature.
  - The message does not show, or the chat log shows `chat.validation_error` in its place: the
    client adds an empty entry.
  - The client removed the signature in the check of CHAT-RECV-008, because the sender has no chat
    session: the client adds no entry.
- **Add an entry:**
  1. When the signature is equal to the signature of the last tracked message, the client adds
     nothing. A tracked message that gave an empty entry also counts as the last one.
  2. The new entry goes to the end of the window, and the first entry leaves the window.
  3. The count of new entries adds 1. When the count is then more than 64, the client sends
     `chat_ack` with the count as the offset. The count becomes 0.
- **Time of the track:** with a chat delay (CHAT-OPT-003), the client tracks a message when the
  message leaves the queue.
- **Send:** for each `chat` and each `chat_command_signed`, the client does these steps:
  1. `offset` is the count of new entries. The count becomes 0.
  2. Bit `i` of `acknowledged` is 1 when entry `i` is not empty. Entry 0 is the oldest entry.
  3. The list of last seen signatures has the signature of each entry that is not empty, in the
     order of the window. These entries become acknowledged.
  4. `checksum` is the checksum of this list (CHAT-CHK-002).
- **Signature:** in a signed session, the client signs each message with the private key of its
  profile key pair. The algorithm and the payload are those of CHAT-CHK-004.
  - The index starts at 0 for a new chat session, and each signature adds 1.
  - For `chat`, the content is the `message` field.
  - For `chat_command_signed`, each message argument is one message, in the order of the parse. The
    content is the value of the argument. All messages of one packet have the same timestamp, salt
    and list of last seen signatures.
- **End of the play phase:** the client sends `chat_ack` with the count before it goes back to the
  configuration state. It does not send the packet when the count is 0.
- **`chat_ack`:** the packet has one field, the offset (VarInt).

Provenance: `source_suggested`. Kind: client agreement; wire for the fields. Confidence: high.
Experiment: join an online server with two signed-in clients. One client sends three messages. The
other client then sends one message. Its `offset` is 3, and the bits 17, 18 and 19 of
`acknowledged` are 1. Then send 65 messages to a client that sends nothing. It sends one `chat_ack`
with the offset 65.

### CHAT-SES-001: Chat session data

- **Observer:** the vanilla client and the vanilla server.
- **Behavior:** the chat session data has these fields, in this order:

| Field | Type | Value |
|-------|------|-------|
| session id | UUID | the id of the chat session |
| expiry | Long | the time at which the profile key expires, in milliseconds after 1970-01-01T00:00:00Z |
| public key | Byte Array (512) | the RSA public key of the profile key, in the X.509 encoding |
| key signature | Byte Array (4096) | the signature of the profile key |

- **Places:** the serverbound packet `chat_session_update` is one chat session data. The action
  "initialize chat" of `player_info_update` carries an Optional chat session data for each player.
- **Errors:** a public key that is not a valid X.509 RSA key is a decode error of the packet, in the
  two directions. Such a key is, for example, empty, of another algorithm or followed by more
  bytes. The decode does not check the size of the key. A Byte Array longer than its limit is a
  decode error.
- **Result of a decode error:** for `chat_session_update`, the server disconnects the player with
  `disconnect.genericReason`. For `player_info_update`, the client closes the connection.
- **Key signature:** the decode does not check the key signature. The server checks it when it
  handles the packet (CHAT-SES-002, step 4). A client that gets a key signature that is not valid
  stays connected, and the player of that entry has no chat session on that client.
- **Versions:** the form is the same from protocol 772 to protocol 778.

Provenance: `source_suggested`. Kind: wire. Confidence: medium. Experiment: join an online server
with a signed-in vanilla client. Record `chat_session_update` and `player_info_update`, and
confirm the four fields.

### CHAT-SES-003: Start and change of a chat session on the client

- **Observer:** the server, which gets `chat_session_update`.
- **Inputs:** the two last Booleans of the `login` packet. The first is "online mode". The second is
  "enforces secure chat".
- **Behavior:**
  1. At each `login`, the client has no chat session. The window of CHAT-SEND-006, the signature
     cache (CHAT-RECV-010) and the global index (CHAT-RECV-006) also start again.
  2. When "online mode" is true, the client gets its profile key pair (CHAT-SES-004). When it is
     false, the session stays unsigned.
  3. In the first tick after the client has the pair, it makes a random session id. It then sends
     `chat_session_update` with the session id and the profile key. This step needs a player with
     the UUID of the account.
  4. When the client cannot get a pair, it sends no `chat_session_update`. The session stays
     unsigned.
  5. In a signed session, the client asks for a new pair when the refresh time of its pair is in
     the past. It asks at most one time in an hour. When the new pair is not equal to the old one,
     the client does step 3 again. The index of CHAT-SEND-006 starts again at 0.
- **Postconditions:**
  - The client does not wait for the pair. A message that the player sends before step 3 has no
    signature.
  - "Enforces secure chat" does not change these steps.
  - The server holds no chat session at the start of a play phase. A respawn and a change of
    dimension keep the chat session.

Provenance: `source_suggested`. Kind: semantic; wire for the order of the two Booleans; unspecified
for the limit of one hour. Confidence: high. Experiment: join a server in online mode with a
signed-in client. Record one `chat_session_update` after `login`. Join an offline server. The client
sends none (CHAT-SEND-005).

### CHAT-SES-004: The keys of the Minecraft services

- **Observer:** the vanilla client and the vanilla server, which accept only a key signature of the
  services.
- **Addresses:** the discovery document `https://discovery.minecraftservices.com/minecraft/client`
  names the two addresses (`login.md`, LOGIN-SES-001).

| Group, member | Value | Request |
|---------------|-------|---------|
| `authentication`, `getPublicKeys` | `https://api.minecraftservices.com/publickeys` | GET, with no access token |
| `player`, `getCertificates` | `https://api.minecraftservices.com/player/certificates` | POST, with the access token of the player as a bearer token |

- **Services keys:** the answer of `getPublicKeys` is a JSON object with the arrays
  `profilePropertyKeys`, `playerCertificateKeys` and `authenticationKeys`. Each entry is an object
  with the string `publicKey`. The string is the Base64 text of an RSA public key in the X.509
  encoding.
  - The services keys for profile keys are the entries of `playerCertificateKeys`.
  - The array can have more than one key. A key signature is valid when it is valid for one of them.
  - The client and the server each read the keys. No packet carries them.
- **Profile key pair:** the answer of `getCertificates` is a JSON object with these members:

| Member | Value |
|--------|-------|
| `keyPair.privateKey` | a PEM text with the label `RSA PRIVATE KEY`; the content is the PKCS #8 encoding |
| `keyPair.publicKey` | a PEM text with the label `RSA PUBLIC KEY`; the content is the X.509 encoding |
| `publicKeySignatureV2` | the Base64 text of the key signature |
| `expiresAt` | the expiry, an ISO 8601 text |
| `refreshedAfter` | the refresh time, an ISO 8601 text |

- **Key signature:** the services sign these bytes with SHA-1 and RSA PKCS #1 v1.5:

| Field | Form |
|-------|------|
| player | UUID of the player, 16 bytes, big-endian |
| expiry | Long, big-endian, in milliseconds after 1970-01-01T00:00:00Z |
| public key | the bytes of the X.509 encoding, with no length before them |

- **Errors:** a process that never got the services keys has no services key. CHAT-SES-002, step 3,
  states the result on the server, and CHAT-SES-005 the result on the client. When a later request
  fails, the process keeps the last keys that it got.
- **Refresh:** the game asks for the services keys at its start, and then one time each 24 hours.

Provenance: `documentation` for the addresses and the form of the services keys.
`source_suggested` for the profile key pair and for the bytes of the key signature. Kind: wire;
unspecified for the time of a request. Confidence: high; medium for the refresh. Experiment: send a
GET request to the discovery URL and to the address of `getPublicKeys`. The first answer names the
two addresses. The second answer has the three arrays.

### CHAT-CHK-001: Checks of `chat_command_signed` on a connection with no signed message

- **Observer:** the vanilla client and a modified client: the run, the broadcast, the error
  message and the disconnect reason.
- **Inputs:** a `chat_command_signed` packet from a player with no chat session (CHAT-SES-002),
  on a server that does not enforce secure chat (section 0). The rule applies when the server
  sent no `player_chat` with a signature on the connection. This is the case of each player of
  an offline server. CHAT-CHK-003 states the case of a player with a chat session, and each
  packet on a server that enforces secure chat.
- **Behavior:** the server applies these checks in this order. The first check that fails
  stops the packet, and the command does not run.
  1. **Last seen messages.** The server accepts the fields only when all of these conditions
     are true:
     - `offset` is 0;
     - each of the 24 bits of `acknowledged` is 0;
     - `checksum` is 0 or 1.

     Otherwise the server disconnects the player with the translation
     `multiplayer.disconnect.chat_validation_failed`.
  2. **Characters.** The check of `commands-packet.md`, CMDP-EXEC-002, step 1.
  3. **Argument signatures.** An empty array passes. Otherwise the server parses the command
     line as CHAT-SEND-004, step 1, states it, with the source of the player. The name of each
     entry must be the name of a message argument of the parse. Two entries with the same name
     are allowed. Each message argument of the parse must have an entry. When one of these
     conditions is false, the server sends the player one `system_chat` with
     `chat.disabled.invalid_command_signature` in red, and the overlay flag false. The player
     stays connected.
  4. **Run.** The server runs the command line as `commands-packet.md`, CMDP-EXEC-002, step 2,
     states it. A message argument gives a player run (`command-say.md`, CMD-SAY-007).
- **Postconditions:**
  - The server does not check the signature bytes of an entry, the timestamp or the salt. A
    timestamp of 0 or one hour back is accepted.
  - The checksum 0 accepts each list of last seen messages.
  - The packets of CHAT-SEND-004 and CHAT-SEND-005 pass each check.
- **Edge cases:**
  - `list` with no entry runs. `list` with an entry `message` gets the red error.
  - `execute as @s run say hi` in `chat_command_signed` with no entry runs. The broadcast is
    `disguised_chat`, because the line has no message argument. With an entry `message`, it
    gets the red error.
  - When the last seen fields and the characters are both wrong, the reason is
    `multiplayer.disconnect.chat_validation_failed`.

Provenance: `source_suggested_black_box_confirmed`, except one condition of step 3. The
condition "each message argument must have an entry" is `source_suggested`: no command of the
game has two message arguments. Kind: semantic; wire for the disconnect reasons and the error
message. Confidence: high. Experiment: run
`tools/vanilla-server/experiments/chat-command-checks/run.sh <dir>`. The record of one run is in
the folder `record` of that experiment. `checks.jsonl` holds the result of each case of
`client.py`, `respawn.jsonl` the messages of `chatrespawner`, `vanilla.jsonl` the packets that
the vanilla client gets, and `console.log` the console. The script starts an offline
server with the default secure profile setting. A raw client `chatcrafter` sends one crafted
packet for each case of `client.py`, and connects again after each disconnect. The checksum 0,
the timestamps 0 and one hour back, the salt 0 and an entry `message` with 256 zero bytes each
give a `player_chat` with no signature. An entry `nope` and an entry on `list` give the red
error. The offsets 1 and −1, the bits 0, 19 and 20, and the checksum 2 each give the disconnect
reason `multiplayer.disconnect.chat_validation_failed`. `say a§b` gives
`multiplayer.disconnect.illegal_characters`, and the same line with the checksum 2 gives
`multiplayer.disconnect.chat_validation_failed`.

### CHAT-CHK-002: Last seen messages on the server

- **Observer:** the vanilla client, whose acknowledgements must pass, and the disconnect reason.
- **State:** for each play phase of a connection, the server keeps a window of entries. At the
  start, the window holds 20 empty entries. An entry is empty, pending or acknowledged. An entry
  that is not empty holds one signature.
- **Behavior:**
  1. **Track.** The server sends a `player_chat` with a signature on the connection. It then adds
     a pending entry with that signature at the end of the window. It adds no entry when the
     signature is equal to the signature of the last entry that it added. When the window then
     holds more than 4096 entries, the server disconnects the player with
     `multiplayer.disconnect.too_many_pending_chats`.
  2. **Offset.** `chat`, `chat_command_signed` and `chat_ack` carry an offset `o`. Let `n` be the
     number of entries in the window. The offset must be in the range 0 to `n − 20`. The server
     removes the first `o` entries of the window.
  3. **Acknowledged bits.** For `chat` and `chat_command_signed`, the server then reads the bits
     of `acknowledged`. A bit at a position from 20 to 23 must be 0. For each position `i` from 0
     to 19:
     - When bit `i` is 1, entry `i` must not be empty. The entry becomes acknowledged. Its
       signature goes to the end of the list of last seen signatures.
     - When bit `i` is 0, entry `i` must not be acknowledged. The entry becomes empty.
  4. **Checksum.** The checksum byte must be 0, or equal to the checksum of the list of last seen
     signatures of step 3.
  5. A failure in step 2, 3 or 4 disconnects the player with
     `multiplayer.disconnect.chat_validation_failed`. `chat_ack` has only step 2.
- **Checksum:** all arithmetic is on signed 32-bit integers, and an overflow wraps.
  1. For one signature, start with `h` = 1. For each of its 256 bytes `b`, read as a signed
     value from −128 to 127, set `h` to `31 · h + b`.
  2. For the list, start with `c` = 1. For each signature in order, set `c` to `31 · c + h` of
     that signature.
  3. The checksum is the low 8 bits of `c`. When these bits are 0, the checksum is 1.
- **Postconditions:**
  - The checksum of an empty list is 1 (CHAT-SEND-005).
  - An entry that is acknowledged stays acknowledged until an offset removes it.
  - The list of last seen signatures is part of the signed body of a message (CHAT-CHK-004).

Provenance: `source_suggested_black_box_confirmed` for steps 2 to 5 with a window of empty
entries, for `chat_command_signed` and `chat_ack`. `source_suggested` for `chat` and for the
rest: each case of `chat` in the experiment has valid last seen fields. Kind: wire; client
agreement for the window. Confidence: high. Experiment: the record of CHAT-CHK-001, the cases
`offset-one`, `offset-negative`, `ack-bit-0`, `ack-bit-19`, `ack-bit-20`, `ack-offset-zero`,
`ack-offset-one` and `checksum-two`. A pending entry needs a signed `player_chat` on the
connection. The raw client has no key that the services signed for its UUID. Thus it cannot make
a session that passes CHAT-SES-002, step 4.

### CHAT-CHK-003: Order of the checks of `chat` and `chat_command_signed`

- **Observer:** the player who sends the packet, and the other players.
- **Inputs:** a `chat` or a `chat_command_signed` from a player. CHAT-CHK-001 states the case of a
  `chat_command_signed` from a player with no chat session and an empty window, on a server that
  does not enforce secure chat. On a server that enforces secure chat, this rule applies also to
  a player with no chat session. Then each message that step 4 checks fails with
  `chat.disabled.missingProfileKey` (CHAT-CHK-004).
- **Behavior:** the server applies these checks in this order. The first check that fails stops
  the packet. The message is then not broadcast, and the command does not run.
  1. **Last seen messages.** CHAT-CHK-002, steps 2 to 5.
  2. **Characters.** The check of `commands-packet.md`, CMDP-EXEC-002, step 1, on the message or
     on the command line.
  3. **Chat visibility.** Only for `chat`. The check fails when the last `client_information`
     of the player has the chat visibility "Hidden". Then the server sends the player one
     `system_chat` with `chat.disabled.options` in red, and the overlay flag false. The player
     stays connected. A `chat_command_signed` has no such check.
  4. **Message check.** Each error of this step is one `system_chat` to the player, with the
     translation of the error in red and the overlay flag false. The player stays connected.
     The first error stops the step.
     - For `chat`, the server checks one message (CHAT-CHK-004). The content is the `message`
       field, and the signature is the `signature` field. The timestamp, the salt and the last
       seen signatures are the fields of the packet.
     - For `chat_command_signed`, the server parses the command line as CHAT-SEND-004, step 1,
       states it, with the source of the player. When the array of argument signatures is
       empty, the server checks each message argument, in the order of the parse, as one
       message:
       - The content is the value of the argument. The message has no signature.
       - The timestamp is the current time of the server. The salt is 0. The list of last seen
         signatures is empty.
     - When the array of argument signatures of a `chat_command_signed` is not empty, the
       server takes each entry in the order of the array:
       1. When the name of the entry is not the name of a message argument of the parse, the
          error is `chat.disabled.invalid_command_signature`. When the player has a chat
          session, its state (CHAT-CHK-004) ends.
       2. Else the server checks one message (CHAT-CHK-004). The content is the value of the
          argument with that name. The signature is the signature of the entry. The timestamp,
          the salt and the last seen signatures are the fields of the packet.
       3. After the last entry, each message argument of the parse must have an entry. Else the
          error is `chat.disabled.invalid_command_signature`. The state does not end. This
          check applies only to an array that is not empty. An empty array has no such check.
  5. **Result.** `chat` broadcasts the message. `chat_command_signed` runs the command, and a
     message argument gives a player run (`command-say.md`, CMD-SAY-007).
- **Postconditions:**
  - The salt has no check of its own. It is part of the signed body (CHAT-CHK-004).
  - A failure of steps 1 and 2 disconnects the player. A failure of steps 3 and 4 does not.
  - Each entry that passes CHAT-CHK-004 before an error of step 4 stays checked. Thus the index
    of the state keeps the 1 that each such entry added.
- **Edge cases:**
  - For `say x`, the entries `message` with a bad signature and then `nope` give the error of
    CHAT-CHK-004 for the first entry, for example `chat.disabled.invalid_signature`. The entry
    `nope` is not taken.
  - The entries `nope` and then `message` give `chat.disabled.invalid_command_signature`.
  - The vanilla client does not send an entry that does not match the parse.

Provenance: `source_suggested_black_box_confirmed` for a `chat_command_signed` from a player
with no chat session, and for steps 3 to 5 of a `chat` from that player. `source_suggested` for
steps 1 and 2 of a `chat`, for a player with a chat session, and for the order of the entries in
step 4. Kind: semantic; wire for the
disconnect reasons and the error messages; unspecified for the edge case. Confidence: high.
Experiment: the record of CHAT-CHK-001, the cases `chat`, `chat-signature-junk`,
`chat-hidden` and `command-hidden`. With the chat visibility "Hidden", a `chat` gives the red
`chat.disabled.options`, and a `chat_command_signed` with `say` runs. A `chat` with 256 bytes in
the signature field gives a `player_chat` with no signature. The raw client cannot make a chat
session (CHAT-CHK-002).

### CHAT-CHK-004: The check of one message

- **Observer:** the player who sends the message. A failure gives the player a red error.
- **Inputs:** a content, a timestamp in milliseconds, a salt, the list of last seen signatures,
  an optional signature, and the chat session of the player.
- **With no chat session:** when the server enforces secure chat, the check fails with
  `chat.disabled.missingProfileKey`. Otherwise the check passes, and the message gets these
  values:
  - no signature;
  - the timestamp of the current time of the server;
  - the salt 0;
  - an empty list of last seen signatures.

  The signature, the timestamp, the salt and the last seen signatures of the input are ignored.
- **With a chat session:** the server keeps a state for the chat session. The state has an index,
  which starts at 0, and a last timestamp, which starts at 1970-01-01T00:00:00Z. The state can
  end. The checks are in this order, and the first failure stops the check:
  1. The input has no signature: `chat.disabled.missingProfileKey`.
  2. The expiry of the profile key is before the current time of the server:
     `chat.disabled.expiredProfileKey`.
  3. The state has ended: `chat.disabled.chain_broken`.
  4. The timestamp is before the last timestamp: `chat.disabled.out_of_order_chat`. The state
     ends.
  5. The last timestamp becomes the timestamp.
  6. The signature is not valid for the payload below, with RSA PKCS #1 v1.5 and SHA-256 and the
     public key of the chat session: `chat.disabled.invalid_signature`. The state ends.
  7. The check passes, and the message has the signature. The index adds 1. When the index was
     2147483647, the state ends instead.
- **Payload:** the bytes of these fields, in this order. Each integer is big-endian.

| Field | Form |
|-------|------|
| version | Int, the value 1 |
| sender | UUID of the player |
| session id | UUID of the chat session (CHAT-SES-001) |
| index | Int, the index of the state |
| salt | Long |
| timestamp | Long, the timestamp in whole seconds after 1970-01-01T00:00:00Z, rounded down |
| content length | Int, the number of bytes of the content in UTF-8 |
| content | the content in UTF-8 |
| last seen count | Int |
| last seen signatures | each signature of the list, 256 bytes each |

- **Postconditions:**
  - A timestamp that is equal to the last timestamp passes.
  - A message older than five minutes passes. The vanilla server writes a warning to its log.
    The console line of its broadcast has the mark "not secure" (`server-console.md`,
    CON-OUT-002).
  - Failures 1 and 2 do not end the state. After the state ends, each later message of that
    chat session that passes checks 1 and 2 fails with `chat.disabled.chain_broken`. Only a new chat session
    (CHAT-SES-002) starts a new state.

Provenance: `source_suggested_black_box_confirmed` for the case with no chat session.
`source_suggested` for the case with a chat session. Kind: semantic; wire for the payload and the
error messages. Confidence: high. Experiment: the record of CHAT-CHK-001, the case
`chat-signature-junk`. An offline server does not enforce secure chat. A junk signature gives a
message with no signature. The client of the experiment sends a random salt. In `vanilla.jsonl`,
the `player_chat` of `c-chat` has the salt 0 and no last seen signature. The timestamp of the
current time of the server is `source_suggested`.

### CHAT-SES-002: `chat_session_update` on the server

- **Observer:** the player who sends the packet, and the other players, who get the chat
  session in `player_info_update`.
- **Inputs:** one chat session data (CHAT-SES-001) from a player.
- **Behavior:**
  1. When the player has a chat session with the same profile key (expiry, public key and key
     signature), the server does nothing.
  2. When the player has a chat session, and the new expiry is before the expiry of that
     session, the server disconnects the player with
     `multiplayer.disconnect.expired_public_key`.
  3. When the server has no services key, it ignores the packet.
  4. The key signature must be valid for one services key. CHAT-SES-004 states the algorithm and
     the payload. Otherwise the server disconnects the player with
     `multiplayer.disconnect.invalid_public_key_signature`.
  5. The new chat session replaces the old one, with a new state of CHAT-CHK-004. The server
     sends `player_info_update` with the action "initialize chat" for the player to each online
     player (CHAT-SES-005).
- **Postconditions:**
  - Step 1 compares only the profile key. A new session id with the same profile key has no effect.
  - The server does not check the expiry of a first chat session here. Each message of an
    expired chat session fails with `chat.disabled.expiredProfileKey` (CHAT-CHK-004).
  - The server gives no grace period to the expiry. The grace period of CHAT-RECV-008 is only on
    the client.
  - The server checks the packet also in offline mode, when it has a services key.

Provenance: `source_suggested_black_box_confirmed` for step 4;
`source_suggested` for the rest. Kind: semantic; wire for the payload and the disconnect reasons.
Confidence: high. Experiment: the experiment of CHAT-CHK-001. The raw client sends a
`chat_session_update` with a public key that it made, an expiry one day later, and 512 zero bytes
as the key signature. The offline server disconnects it with
`multiplayer.disconnect.invalid_public_key_signature`.

### CHAT-SES-005: Relay of a chat session to the clients

- **Observer:** the vanilla client, which checks each `player_chat` with the chat session that it
  has for the sender.
- **On the server:**
  1. The entry of a player in the `player_info_update` of a join has the action "initialize chat".
     This applies to the entry of the new player and to each entry that the new player gets.
  2. The Optional chat session data is absent when the player has no chat session. It is also
     absent when the profile key is expired at the time of the send.
  3. After CHAT-SES-002, step 5, the server sends the update to each online player, also to the
     player of the chat session.
  4. The update comes after each message that the server checked with the old chat session. It comes
     before each message that the server checked with the new one.
- **On the client,** the action "initialize chat" for a player in the player list does this:
  1. The player has no chat session when one of these conditions is true:
     - the client has no services key;
     - the Optional is absent;
     - the key signature is not valid for the UUID of the player (CHAT-SES-004).
  2. Otherwise the chat session replaces the old one, with a new state of CHAT-RECV-008.
  3. A new entry of the player list has no chat session.
- **Postconditions:** the client does not check the expiry at this time. It stays connected in each
  case.

Provenance: `source_suggested`. Kind: client agreement. Confidence: high. Experiment: join an online
server with two signed-in clients. Each client gets the chat session of the other in
`player_info_update`. A message of each one shows with no tag on the other client.

### CHAT-SES-006: A server that relays no chat session

- **Observer:** the vanilla client.
- **Behavior:** a server can work with no relay of chat sessions. All of these conditions must then
  be true at the same time:
  1. "Initialize chat" is absent for each player, always.
  2. Each `player_chat` has no signature, the index 0 and an empty list of last seen signatures. The
     timestamp is the current time of the server, and the salt is 0 (CHAT-CHK-004).
  3. The Boolean "enforces secure chat" of `login` is false. The status response has no
     `enforcesSecureChat` with the value true (`status.md`).
  4. The server applies CHAT-CHK-002 with a window that holds only empty entries.
- **`chat_session_update`:** the server does one of these:
  - It applies CHAT-SES-002, steps 1 to 4, and sends no `player_info_update`.
  - It ignores the packet, as a server with no services key does.
- **Received signatures:** the server can ignore the signature of a received message. It can also
  apply CHAT-CHK-004 with the chat session of the sender. It then removes the signature from the
  message that it sends.
- **Result on the vanilla client:**
  - Each message shows as usual, with the tag "not secure" (CHAT-LOG-005).
  - With "Only Show Secure Chat" on, no message of a player shows.
  - The client sends signatures in its own messages. It sends no `chat_ack`, because it tracks no
    message.
  - The client shows the toast of CHAT-RECV-011.
- **Combinations that fail:**
  - The server relays a chat session, but it sends messages of that player with no signature. The
    client shows `chat.validation_error` for the first such message and for each later message
    (CHAT-RECV-008).
  - The server sets "enforces secure chat", but it relays no chat session. The client shows
    `chat.validation_error` for each message of a player.
  - The server sends a signature, but it relays no chat session. The client does not track the
    message (CHAT-SEND-006). The window of the server then has an entry that the client does not
    have. A window that only grows ends in `multiplayer.disconnect.too_many_pending_chats`.
- **Postconditions:** a server that relays chat sessions must also do all of these:
  - the checks of CHAT-CHK-003 and CHAT-CHK-004;
  - the relay of signatures (CHAT-RECV-007);
  - the pending entries of CHAT-CHK-002.

  A server that enforces secure chat must relay chat sessions.

Provenance: `source_suggested` for the results on the client; `design` for the permission. The
reason: a vanilla server with no services key sends the same packets. Kind: client agreement.
Confidence: high. Experiment: run a vanilla server in online mode with
`enforce-secure-profile=false` and no route to the services keys. Join with two signed-in clients.
Each message shows with the tag "not secure".

---

## 3. Received messages

### CHAT-RECV-001: `system_chat`

| Field | Type |
|-------|------|
| content | Text component |
| overlay | Boolean |

- **Behavior:**
  - When `overlay` is true, the content becomes the overlay message (CHAT-RECV-005). The
    chat log does not change.
  - When `overlay` is false, the client adds a message with the source "server system" and
    the tag "system, single player" (CHAT-LOG-005). The client adds it only when the player
    can receive system messages (CHAT-OPT-002).
- **Postconditions:** the content shows as it is, with no decoration.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: send
`system_chat` with `{"text":"a"}` and `overlay` false. The chat log shows `a`.

### CHAT-RECV-002: `player_chat`

| Field | Type |
|-------|------|
| global index | VarInt |
| sender | UUID |
| index | VarInt |
| signature | Optional Signature |
| body: content | String (256) |
| body: timestamp | Long |
| body: salt | Long |
| body: last seen | Array of packed signature, at most 20 |
| unsigned content | Optional Text component |
| filter type | VarInt: 0 pass through, 1 fully filtered, 2 partly filtered |
| filter mask | present for type 2 only: a VarInt count, then that number of bytes; bit `i` is bit `i mod 8` of byte `i / 8` |
| chat type | Chat type |
| sender name | Text component |
| target name | Optional Text component |

A packed signature is a VarInt `v`. When `v` = 0, a Signature follows. When `v` > 0, it refers
to the entry `v − 1` of the signature cache.

- **Behavior:**
  1. The client counts `player_chat` packets from 0 after each `login` packet (CHAT-RECV-006).
     If the global index is not equal to the count, the client disconnects with
     `multiplayer.disconnect.bad_chat_index`. If a packed signature of the last seen list refers to
     an empty entry of the signature cache, the client disconnects with
     `multiplayer.disconnect.invalid_packet`. Otherwise the client updates the signature cache
     (CHAT-RECV-010).
  2. If the sender is not in the player list, the client adds the decoration of the chat type
     around `chat.validation_error` in red italic (CHAT-RECV-004). The tag is "error". Stop.
  3. Check the message (CHAT-RECV-008). If the check fails, do the same as step 2. Stop.
  4. The content is the unsigned content when it is present. Otherwise it is the literal text
     of the body content. When the option "Only Show Secure Chat" is on, the unsigned content
     is ignored.
  5. When the option "Only Show Secure Chat" is on, the client does not show a message with the
     tag "not secure".
  6. A fully filtered message does not show. For a partly filtered message, the content is
     the body content, with each code unit whose mask bit is 1 replaced by `#`. Each run of
     `#` is dark gray (`555555`), with the hover text `chat.filtered`.
  7. Add a message with the source "player": the decoration of the chat type around the
     content, and the tag that CHAT-RECV-008 gives.
- **Postconditions:**
  - Steps 4 to 7 apply only when the player can receive player messages (CHAT-OPT-002).
  - On an offline server, each message from another player has the tag "not secure".
  - A message of a player that the user blocked does not show, also not as
    `chat.validation_error`.

Provenance: `source_suggested`. Kind: semantic; wire for the table and step 1. Confidence:
medium. Experiment: on an offline server with two players, one sends `hi`. The other client
shows `<Name> hi` with a gray indicator, and the tooltip of the indicator is
`chat.tag.not_secure`.

### CHAT-RECV-003: `disguised_chat`

| Field | Type |
|-------|------|
| message | Text component |
| chat type | Chat type |
| sender name | Text component |
| target name | Optional Text component |

- **Behavior:** when the player can receive player messages, the client adds a message with
  the source "player". The text is the decoration of the chat type around the message. The
  tag is "system".
- **Postconditions:** the chat delay of CHAT-OPT-003 applies.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: on a vanilla
server in offline mode, run `/say hi` from the console. The chat shows `[Server] hi` with a gray
indicator.

### CHAT-RECV-004: Decoration of a chat type

- **Inputs:** a chat type, a sender name, an optional target name and a content.
- **Behavior:** the `chat` decoration of the chat type gives the text:
  1. Make the list of arguments. For each entry of `parameters`, in order: `sender` gives the
     sender name, `target` gives the target name or the empty text, `content` gives the
     content.
  2. The text is the translation of `translation_key` with these arguments.
  3. The style of the decoration applies to the translation. The arguments keep their own
     styles.
- **Postconditions:** the vanilla chat type `minecraft:chat` gives `<%s> %s` (`chat.type.text`)
  with the sender name and the content.

The fields of a chat type are in `registry-fields.md`, REG-FLD-102. The client reads them from
the synced registry, so a data pack can add a chat type with no change to the client.

Provenance: `source_suggested` (data pack file `data/minecraft/chat_type/chat.json`). Kind:
semantic. Confidence: medium. Experiment: add a chat type with `"translation_key": "%s: %s"` to
a pack, and send a `disguised_chat` with it.

### CHAT-RECV-005: The overlay message

- **Inputs:** a `system_chat` with `overlay` true, or a `set_action_bar_text` with one Text
  component.
- **Behavior:**
  1. The text replaces the overlay message. The time left becomes 60 ticks.
  2. Each tick, the time left decreases by 1, while the game is not paused.
  3. The overlay shows while the time left is above 0. With `t` = the time left minus the
     partial tick, the alpha is `min(255, floor(t · 255 / 20))`. It does not show when the
     alpha is 0 or less.
  4. The text is centred on x = `W / 2`, with its top at `H − 72`. Its colour is white with
     that alpha.
  5. When "Text Background" is "Everywhere", a backdrop is behind the text. It extends 2 GUI
     units on each side. Its colour is black with the text background opacity, times the
     text colour. With "Chat", there is no backdrop.
- **Postconditions:** the overlay shows for 3 s. It fades out during the last 1 s. The chat
  visibility option does not hide it. It is hidden while the HUD is hidden, and while the level
  loading screen shows (`client-hotbar.md`, CHB-HUD-003).

Provenance: `source_suggested`; `source_suggested_black_box_confirmed` for the hidden overlay
while the level loading screen shows, by the experiment of `client-hotbar.md`, CHB-HUD-003. Kind: layout for steps
3 to 5, semantic for the rest. Confidence: medium. Experiment: send `set_action_bar_text` with
`a`. Record the screen. The text stays opaque for 2 s, then fades for 1 s.

### CHAT-RECV-006: The global index of `player_chat`

- **Observer:** the vanilla client. A wrong global index disconnects it with
  `multiplayer.disconnect.bad_chat_index` (CHAT-RECV-002, step 1).
- **Behavior:**
  1. The server keeps one global index for each play phase of a connection. A play phase starts
     when the server sends the `login` packet. The global index is 0 at the start of a play
     phase.
  2. The server writes the global index into each `player_chat` that it sends on the
     connection. Then it adds 1 to the global index. `system_chat` and `disguised_chat` do not
     change the global index.
  3. The global index is a signed 32-bit integer. After 2147483647, the next value is
     −2147483648. At this value the server does not disconnect the player, and it does not set
     the global index to 0.
  4. The client counts in the same way. It sets its count to 0 when it receives `login`. Its
     count also goes from 2147483647 to −2147483648.
- **Postconditions:**
  - The packet after the global index 2147483647 carries −2147483648, the VarInt
    `80 80 80 80 08`. The vanilla client accepts it.
  - A new connection starts at 0. A respawn and a change of dimension do not change the global
    index, because they do not start a play phase.
  - A return to the configuration state ends the play phase. The next `login` starts a new play
    phase at 0.

Provenance: steps 1 and 2 `source_suggested_black_box_confirmed`. Step 3 is `design`: the
server keeps the counter of the vanilla client, and no experiment can send 2^31 packets. Step 4
and the rule for the configuration state are `source_suggested`. Kind: client agreement; wire
for the VarInt. Confidence: high. Experiment: the record of CHAT-CHK-001. In `checks.jsonl`, the
raw client gets the global indices 0 to 5 for its first six messages on one connection. After a
disconnect it connects again, and its next message has the global index 0. In `vanilla.jsonl`,
the vanilla client gets the global indices 0 to 17 in order on its one connection, and it does
not disconnect. In `respawn.jsonl`, `chatrespawner` runs `say` before it dies, after its
respawn, and in the nether. Its messages have the global indices 0, 1 and 2.

### CHAT-RECV-007: `player_chat` for a signed message on the server

- **Observer:** the vanilla client, which checks the signature (CHAT-RECV-008).
- **Inputs:** a message that passed CHAT-CHK-004 with a signature, and a receiver.
- **Behavior:** the server writes these values into `player_chat`:

| Field | Value |
|-------|-------|
| index | the index that the payload of CHAT-CHK-004 had |
| signature | the signature, always as 256 bytes |
| body: content, timestamp, salt | the values that the sender signed; the timestamp is in milliseconds |
| body: last seen | the list of last seen signatures that the sender signed, in the same order |
| unsigned content | absent, or the text that the server shows in place of the content |

  The server then updates the signature cache of the receiver (CHAT-RECV-010), and adds a pending
  entry to the window of the receiver (CHAT-CHK-002, step 1).
- **Postconditions:**
  - The signature covers no other field of the packet. The unsigned content, the filter mask, the
    chat type and the names are outside the signature.
  - A receiver that gets no packet gets no entry, and its global index does not change.
  - A message that the server makes in the name of a player has no signature. When the server
    relayed a chat session for that player, it sends such a message as `disguised_chat` or
    `system_chat`.

Provenance: `source_suggested`. Kind: client agreement; wire for the table. Confidence: high.
Experiment: the experiment of CHAT-SES-005. Record the `chat` of the sender and the `player_chat` of
the receiver, and compare the fields.

### CHAT-RECV-008: The check of a `player_chat` on the client

- **Observer:** the player who receives the message.
- **Inputs:** a `player_chat` from a sender in the player list, and the time of its arrival.
- **Sender with no chat session on the client:**
  - When the client enforces secure chat, the check fails.
  - Otherwise the check passes. The client removes the signature from the message.
- **Sender with a chat session on the client:** the client keeps a state for the chat session. The
  state has the last message and a flag, and the flag starts as valid. The checks are in this
  order:
  1. The flag is valid.
  2. The current time is not after the expiry of the profile key plus 8 hours.
  3. The message has a signature, and the signature is valid for the payload of CHAT-CHK-004. The
     index is the `index` field of the packet, and the session id is that of the chat session.
  4. The message is equal to the last message, or its index is more than the index of the last
     message. The index can skip values. The first message can have each index.

  When a check fails, the flag becomes invalid. Thus each later message of that chat session also
  fails. Only a new "initialize chat" (CHAT-SES-005) starts a new state. When all checks pass, the
  message becomes the last message.
- **Tag:** a message that passes gets the first tag of this list whose condition is true:

| Tag | Condition |
|-----|-----------|
| none | the client runs a local world, and the sender is its own player |
| not secure | the message has no signature, or it arrived more than 7 minutes after its timestamp |
| modified | the plain text of the decorated message does not contain the body content, or a part of the unsigned content has a font that is not the default font |
| none | each other case |

- **Postconditions:**
  - A failure shows `chat.validation_error` (CHAT-RECV-002, step 2). The client stays connected.
  - The client compares the timestamps of two messages in no check.
  - With "Only Show Secure Chat" on, a message with the tag "not secure" does not show. This
    includes a signed message that arrived too late.

Provenance: `source_suggested`. Kind: semantic. Confidence: high. Experiment: the experiment of
CHAT-SES-005, with a proxy between the server and one client. The proxy removes the signature of one
message of the other player. The client shows `Chat validation error` for this message and for each
later message of that player.

### CHAT-RECV-009: `delete_chat`

- **Observer:** the player who receives the packet.
- **Inputs:** one packed signature (CHAT-RECV-002).
- **Behavior:**
  1. When the packed signature refers to an empty entry of the signature cache, the client
     disconnects with `multiplayer.disconnect.invalid_packet`.
  2. A pending entry with this signature in the window of CHAT-SEND-006 becomes empty. An
     acknowledged entry does not change.
  3. When the message is in the queue of the chat delay (CHAT-OPT-003), it does not show. When its
     turn in the queue comes, the client adds an empty entry for it.
  4. Otherwise the client finds the message with this signature in the chat log. The client
     replaces the message as soon as its age is 60 GUI ticks or more.
  5. The new message has the text `chat.deleted_marker` in gray italic, the source "server system"
     and the tag "system". It keeps the GUI tick of the arrival of the old message.
- **Edge cases:** when the chat log has no message with this signature, nothing changes.
- **Postconditions:** the vanilla server never sends this packet. It does not change the signature
  cache.

Provenance: `source_suggested`; `design` for the empty entry of step 3 (CHAT-DEV-004). Kind:
semantic; deviation for the empty entry of step 3. Confidence: medium. Experiment: send a
`player_chat` with a signature, and `delete_chat` with this signature 1 s later, through a proxy as
in CHAT-RECV-008. The message changes 3 s after its arrival.

### CHAT-RECV-010: The signature cache

- **Observer:** the vanilla client. A reference to a wrong entry makes a signature invalid, and a
  reference to an empty entry disconnects the client (CHAT-RECV-002).
- **State:** the server keeps one cache for each connection, and the client keeps one cache. A cache
  has 128 entries. All entries are empty at each `login`.
- **Behavior:**
  1. The packed signatures of a `player_chat` refer to the cache as it is before that packet.
  2. After the packet, the new cache is the first 128 signatures of this list:
     - the signature of the message, if there is one;
     - its last seen signatures, from the last to the first;
     - the old entries that are not in the two parts above, in their old order.
  3. The client does step 2 for each `player_chat` whose references are valid, also for a message
     that fails its check.
- **Permission:** a server can write each packed signature with `v` = 0. It then needs no cache. A
  vanilla server writes a reference when the cache holds the signature.

Provenance: `source_suggested`; `design` for the permission. The reason: the client accepts the two
forms at each time. Kind: client agreement. Confidence: high. Experiment: the experiment of
CHAT-SES-005. Record all `player_chat` packets of one client, compute the cache, and resolve each
reference. Each resolved signature is the signature of an earlier message.

### CHAT-RECV-011: The toast of a server with no secure chat

- **Observer:** a player.
- **Behavior:** at `login`, the client shows one system toast when it does not enforce secure chat.
  The title is `multiplayer.unsecureserver.toast.title`, and the text is
  `multiplayer.unsecureserver.toast`.
- **Postconditions:** the toast shows one time for a connection. A local world does not show it.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: join an offline
server. The toast shows one time.

---

## 4. The chat log

### CHAT-LOG-001: Messages and lines

- **Behavior:**
  1. A message gets the GUI tick of its arrival. The client tests the message against the
     visibility filter (CHAT-OPT-002). A message that fails is dropped.
  2. The client keeps the 100 newest messages.
  3. The client wraps the message to the wrap width (CHAT-LOG-002). When the tag of the
     message has an icon, the wrap width is 15 GUI units smaller.
  4. A line that continues a wrapped row starts with one U+0020 with no style. A message that
     gives no row gives one empty line.
  5. The client keeps the 100 newest lines.
  6. When the chat is open and the scroll is above 0, each new line adds 1 to the scroll
     (CHAT-LOG-004). The flag "new since scroll" becomes true.
  7. When the option "Colors" is off, the client removes each `§` code and the character after
     it from the text of each message before the wrap.
- **Postconditions:** a change of the chat scale, the width, a height, the text opacity or the
  text background opacity wraps the kept messages again. It also resets the scroll to 0.
- **Edge cases:** a disconnect discards all messages and lines.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: send 150
one-line system messages. Open the chat and scroll to the top. The first line is message 51.

### CHAT-LOG-002: Layout of the lines

- **Inputs:** the chat scale `s`, the chat width `cw` (CHAT-OPT-001), the line spacing `ls`,
  the number of lines `perPage` (CHAT-LOG-004), and an alpha `a` for each line (CHAT-LOG-003).
- **Behavior:** the log uses a local frame. A point (x, y) of the frame is at (`s·(x + 4)`,
  `s·y`) on the GUI.
  - The wrap width is `floor(cw / s)`. The draw width `dw` is `ceil(cw / s)`.
  - The chat bottom `B` is `floor((H − 40) / s)`.
  - The entry height `e` is `floor(9 · (1 + ls))`. The text offset `d` is
    `round(8 · (1 + ls) − 4 · ls)`.
  - Slot `i`, from 0, shows line `scroll + i`. Line 0 is the newest line. The slots are
    `i = 0` to `min(lines − scroll, perPage) − 1`.
  - Slot `i` covers y from `B − (i + 1)·e` to `B − i·e`.
  - A slot with `a` ≤ 0.00001 is not drawn.
  - The background of a slot is the rectangle from x = −4 to `dw + 8`. Its colour is black
    with the alpha `a · tbo`. `tbo` is the text background opacity (CHAT-OPT-001).
  - The text of a slot starts at x = 0, with its top at `B − i·e − d`. Its opacity is
    `a · (0.1 + 0.9 · co)`. `co` is the chat text opacity.
  - When the line has a tag, a bar from x = −4 to −2 covers the slot. Its colour is the
    indicator colour of the tag, with the opacity of the text.
- **Postconditions:** with the default options, a slot is 9 GUI units high, and the newest
  line ends 40 GUI units above the bottom of the GUI.

Provenance: `source_suggested`. Kind: layout. Confidence: medium. Experiment: at the default
options, send one message and take a screenshot. The background covers x 0 to 332, and y
`H − 49` to `H − 40`.

### CHAT-LOG-003: Age and fade of a line

- **Observer:** a player: a line of the closed chat shows for 10 s at the tick rate 20, and
  fades in the last second. The pause screen of a local world stops the fade.
- **Inputs:** the GUI tick `g` now; the GUI tick `g0` of the message of the line (CHAT-LOG-001,
  step 1).
- **Behavior:**
  - The age `t` of a line is `g − g0`, in GUI ticks. All lines of one message have the same age.
  - When the chat is open, `a` = 1 for each line, and the age has no effect.
  - When the chat is closed, `a` = `clamp(10 · (1 − t / 200), 0, 1)²`.
  - The age uses the GUI tick (section 0.1). A frame adds no partial tick to the age.
  - The closed chat draws only while all these conditions are true:
    1. No chat screen is open.
    2. The HUD is not hidden.
    3. The level loading screen does not show (`client-hotbar.md`, CHB-HUD-003).
- **Postconditions:**
  - For `t` ≤ 180, `a` = 1. For `t` from 180 to 200, `a` = `((200 − t) / 20)²`. For
    `t` ≥ 200, the line is not drawn and has no background. At the tick rate 20, these limits
    are 9 s and 10 s.
  - The text and the background of a line use `a` with the options `co` and `tbo`, as
    CHAT-LOG-002 states.
  - While the game is paused, each line keeps its alpha (section 0.1, "Paused" and "GUI
    tick"). Where the pause screen does not pause the game, the lines fade behind it.
  - The GUI tick continues while the chat is open. When the chat closes, each line gets the
    alpha of its age at that time. A line with `t` ≥ 200 is not drawn after the close.

Provenance: `source_suggested`; `source_suggested_black_box_confirmed` for condition 3 of the
closed chat, and for an age that continues while the level loading screen shows, by the
experiment of `client-hotbar.md`, CHB-HUD-003. Kind: semantic. Confidence: high. Experiments:

1. Send a message and record the screen. The line is opaque for 9 s and gone after 10 s.
2. In a local world, send a message. Wait 5 s and press Escape. Wait 20 s and close the pause
   screen. The line is opaque, and it is gone 5 s later.
3. Open the world to LAN and do experiment 2 again. The line is gone when the pause screen
   closes.
4. Send a message, open the chat at once and wait 15 s. Close the chat. The line is not drawn.
5. Run `/tick rate 10` and send a message. The line is opaque for 18 s and gone after 20 s.

### CHAT-LOG-004: Scroll when open

- **Behavior:**
  - The visible height is `floor(v · 160 + 20)`. `v` is the option "Focused Height" when the
    chat is open, and "Unfocused Height" when it is closed.
  - `perPage` is `floor(height / e)`. The chat scale does not change it.
  - The scroll is the number of the newest lines that are below the view. To scroll by `k`,
    add `k` to the scroll. Then:
    - if the scroll is above `lines − perPage`, it becomes `lines − perPage`;
    - if the scroll is 0 or less, it becomes 0, and "new since scroll" becomes false.
  - When the chat screen closes, or after a send, the scroll becomes 0.
- **Scroll bar:** when the chat is open and the log has more lines than slots that show:
  1. `ch` = (the number of slots that show) · `e`. `vh` = `lines · e`.
  2. `q` = `floor(scroll · ch / lines)`. `h` = `floor(ch · ch / vh)`.
  3. The bar covers y from `B − q − h` to `B − q`, in the local frame. Column x = `dw + 4`
     has the colour `3333AA`, or `CC3333` when "new since scroll" is true. Column `dw + 5`
     has the colour `CCCCCC`.
  4. The alpha of both columns is 170 when `q > B`. Otherwise it is 96.
- **Postconditions:**
  - With the default options, the open chat shows 20 lines and the closed chat shows 10.
  - The scroll, the scroll bar and the flag "new since scroll" do not use a clock. They change
    only with new lines, a scroll, a send and a close of the chat screen.

Provenance: `source_suggested`. Kind: semantic; layout for the scroll bar. Confidence: medium.
Experiment: send 30 messages. The closed chat shows the 10 newest. Open the chat. It shows the
20 newest and a scroll bar.

### CHAT-LOG-005: Tags

| Tag | Indicator | Icon | Tooltip key | Given to |
|-----|-----------|------|-------------|----------|
| system, single player | `D0D0D0` | none | `chat.tag.system_single_player` | `system_chat` |
| system | `D0D0D0` | none | `chat.tag.system` | `disguised_chat` |
| not secure | `D0D0D0` | none | `chat.tag.not_secure` | `player_chat` with no signature, or with an old timestamp (CHAT-RECV-008) |
| modified | `606060` | `icon/chat_modified`, 9 × 9 | `chat.tag.modified`, a new line, and the original text in gray | `player_chat` that the server changed (CHAT-RECV-008) |
| error | `FF5555` | none | `chat.tag.error` | `player_chat` that fails its check (CHAT-RECV-008) |

- **Behavior:** the closed chat shows no tooltip and no icon. When the chat is open, for each
  slot that shows a line with a tag:
  1. Draw the bar of CHAT-LOG-002. Then, if the mouse is in the bar, make a tooltip request
     (`client-tooltip.md`, TIP-REQ-001).
  2. If the tag has an icon, and the line is the last line of its message, place the icon:
     - its left edge is at x = `width(line) + 4`, and its width is the width of the icon;
     - its bottom is at the top of the text of the slot + 9, and its top is that bottom − 10.
  3. If the mouse is in the icon rectangle, make a tooltip request.
  4. Draw the icon with its top at the top of the rectangle, if the mouse is in the rectangle,
     or over the text of any line of the same message. "Over the text" means in the hover area
     of a glyph of the line (`client-tooltip.md`, TIP-HOVER-002).
- **Tests of the mouse:** all tests use the local frame of CHAT-LOG-002. The mouse in the local
  frame is (`mx / s − 4`, `my / s`), as real numbers. The mouse is in a rectangle when
  `left ≤ x < right` and `top ≤ y < bottom`.
- **Tooltip request:** the lines are the tooltip text of the tag in the table, wrapped at 210
  GUI units of the font. A line break also starts a new line, so the "modified" tooltip has
  its original text on a new line. The request is at the mouse position in GUI units, with no
  tooltip style.
- **Postconditions:**
  - The bar and the icon show a tooltip only while the chat is open.
  - The tooltip text of a tag is the translation of its key in the current language.

| Key | `en_us` text |
|-----|--------------|
| `chat.tag.system_single_player` | `Server message.` |
| `chat.tag.system` | `Server message. Cannot be reported.` |
| `chat.tag.not_secure` | `Unverified message. Cannot be reported.` |
| `chat.tag.modified` | `Message modified by the server. Original:` |
| `chat.tag.error` | `Server sent invalid message.` |

Provenance: `source_suggested`. Kind: layout for the colours and the rectangles, semantic for the
rest. Confidence: medium. Experiment: send a `system_chat`, open the chat and put the mouse on
the left edge of the line. The tooltip `Server message.` shows.

### CHAT-LOG-006: Clicks in the open chat

- **Behavior:** a left click on the text of a line in the open chat finds the style under the
  mouse.
  - With Shift, if the style has an insertion text, insert it at the caret.
  - Without Shift, if the style has a click event, run it. The event `suggest_command`
    replaces the input with its text.
- **Postconditions:** the other click events are out of scope. CHAT-LOG-007 states hover events.

Provenance: `source_suggested`. Kind: semantic. Confidence: low. Experiment: send a
`system_chat` whose text has the click event `suggest_command` with `/help`. Open the chat and
click it. The input is `/help`.

### CHAT-LOG-007: Hover events in the open chat

- **Behavior:**
  - The text of each slot of the open chat answers the mouse (`client-tooltip.md`,
    TIP-HOVER-002). The test uses the local frame and the scale of CHAT-LOG-002.
  - The line `chat.queue` of CHAT-OPT-003 also answers the mouse. Its style has the hover event
    `show_text` with the translation `chat.queue.tooltip`.
  - The restricted prompt of CHAT-OPT-002 answers the mouse. When its text is wider than the
    draw width `dw`, the screen clips it, and the clipped text has the hover event `show_text`
    with the translation of its prompt. Otherwise it has no hover event.
  - The closed chat does not answer the mouse.
  - The hint lines, the suggestion list and the input box do not answer the mouse.
- **Postconditions:** the tooltip of the hovered text style shows only when no tag and no
  suggestion made a tooltip request in the same frame (CHAT-TIP-001).
- **Edge cases:** the test does not know which content is on top. The text of the chat log
  under the suggestion list or under a hint line still answers the mouse.

| Key | `en_us` text |
|-----|--------------|
| `chat.queue.tooltip` | `Click to display the next message` |
| `chat_screen.restricted` | `Chat is restricted. Click this message for details.` |
| `chat_screen.restricted_friends_only` | `You can only see friends' chat. Click this message for details.` |

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: send a
`system_chat` whose text has the hover event `show_text` with `hi`. Open the chat and put the
mouse on the text. The tooltip `hi` shows. Close the chat. No tooltip shows.

### CHAT-TIP-001: Order of tooltip requests

- **Behavior:** in each frame, the chat screen draws its parts in this order. The first tooltip
  request of the frame draws (`client-tooltip.md`, TIP-REQ-001).
  1. The fill of the input box.
  2. The chat log. It draws the slots from slot 0 upwards. In each slot, it draws the text,
     then the bar of the tag, then the icon of the tag. The bar and the icon can make a tooltip
     request (CHAT-LOG-005). The text can set the hovered text style (CHAT-LOG-007).
  3. The input box.
  4. The suggestion list if it shows, or else the hint lines. A row of the list can make a
     tooltip request (`client-commands.md`, CCMD-LIST-007). The hint lines make none.
  5. The request of the hovered text style, if there is one.
  6. The tooltip.
- **Postconditions:**
  - The order of priority is: the tag, then the suggestion, then the hover event.
  - The tooltip draws above the chat log, the input box, the list and the hint lines.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: send a
`system_chat` with a `show_text` hover event. Type `/execute as @` so that the list covers that
line. Put the mouse on the row `@p` above the line. The tooltip `Nearest player` shows. Type
`/execute `, and put the mouse on a row above the line. The rows have no tooltip, so the tooltip
of the hover event shows.

---

## 5. Options

### CHAT-OPT-001: Options of the chat

| Option | Translation key | Default | Effect |
|--------|-----------------|---------|--------|
| Chat | `options.chat.visibility` | Shown | CHAT-OPT-002 |
| Colors | `options.chat.color` | on | CHAT-LOG-001, step 7 |
| Chat Text Opacity | `options.chat.opacity` | 1.0 | `co` of CHAT-LOG-002 |
| Text Background Opacity | `options.accessibility.text_background_opacity` | 0.5 | `tbo` of CHAT-LOG-002 |
| Text Background | `options.accessibility.text_background` | Chat | with Everywhere, the input box fill is black with `tbo`, and the overlay message has a backdrop |
| Chat Text Size | `options.chat.scale` | 1.0 | `s` of CHAT-LOG-002 |
| Width | `options.chat.width` | 1.0 | `cw` = `floor(v · 280 + 40)`; the default is 320 |
| Focused Height | `options.chat.height.focused` | 1.0 | 180 GUI units (CHAT-LOG-004) |
| Unfocused Height | `options.chat.height.unfocused` | 0.4375 | 90 GUI units |
| Line Spacing | `options.chat.line_spacing` | 0.0 | `ls` of CHAT-LOG-002 |
| Chat Delay | `options.chat.delay_instant` | 0.0 s | CHAT-OPT-003 |
| Command Suggestions | `options.autoSuggestCommands` | on | `client-commands.md`, CCMD-LIST-001 |
| Save Unsent Chats | `options.chat.drafts` | off | CHAT-OPEN-002 |
| Only Show Secure Chat | `options.onlyShowSecureChat` | off | CHAT-RECV-002 |

Each value with no unit is in the range 0 to 1. Chat Delay is in steps of 0.1 s from 0 to 6 s.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: in a new game
directory, open the chat options and read each value.

### CHAT-OPT-002: Chat visibility and restrictions

- **Behavior:** the client computes four abilities from the option "Chat" and the account:

| "Chat" | Send messages | Send commands | Receive player messages | Receive system messages |
|--------|---------------|---------------|-------------------------|-------------------------|
| Shown | yes | yes | yes | yes |
| Commands Only | no | yes | no | yes |
| Hidden | no | no | no | no |

  - On a multiplayer server, the launcher or the account can also forbid chat. Then the
    client cannot send messages and does not receive player messages.
  - A message from the server with the source "server system" needs "receive system
    messages". A message with the source "player" needs "receive player messages".
  - A message that the client makes itself, for example a debug message, passes the filter with
    each value of "Chat" and each restriction (`client-debug-keys.md`, CDBG-MSG-002).
  - The visibility filter drops each message that fails its test (CHAT-LOG-001).
- **Input that is blocked:**
  - A command input is blocked when the client cannot send commands.
  - Chat text that is not blank is blocked when the client cannot send messages.
  - A command input whose client parse contains a message argument is blocked when the
    client cannot send messages (`client-commands.md`, CCMD-PARSE-002).
  - `client-commands.md`, CCMD-HINT-001, shows the restriction line. Enter does nothing.
- **Restricted prompt:** when the open chat is built, it chooses its prompt:
  - with one restriction or more, the prompt is the translation `chat_screen.restricted`;
  - else, when the account can read only the chat of friends, the prompt is the translation
    `chat_screen.restricted_friends_only`;
  - else the chat has no prompt.
  
  The open chat shows the prompt as a line above the newest slot. It is red and underlined, with
  a black background of opacity `tbo`. A click on it opens the screen of restrictions. The
  account flag of the second case comes from the launcher. A client with no such flag takes the
  third case.
- **Postconditions:** a change of the option filters the kept messages again. The client
  reports the option to the server in `client_information`.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: set "Chat" to
"Commands Only", type `hi`. The line `Sending chat messages is not allowed` shows in red, and
Enter keeps the screen open.

### CHAT-OPT-003: Chat delay

- **Behavior:**
  - When the delay is 0, the client shows each message at once.
  - When the delay is above 0, `player_chat` and `disguised_chat` messages go into a queue.
    `system_chat` does not use the queue.
  - The delay uses the wall clock in milliseconds, not the GUI tick.
  - Each tick, while the game is not paused, the client tests the wall time since the last
    shown message. When it is at least the delay, the client shows the next message of the
    queue.
  - While the game is paused, the client shows no message of the queue. Each tick of the pause
    adds the length of that tick (section 0.1, "Tick") to the time of the last shown message.
    Thus the pause does not use up the delay at any tick rate (CHAT-DEV-003).
  - While messages wait, the chat shows the line `chat.queue` with their number, under the
    newest slot at half the text opacity. A click on it in the open chat shows the next
    message.
  - When the delay changes to 0, the client shows all queued messages. While the game is
    paused, it shows them in the first tick after the pause.
- **Postconditions:** a disconnect shows all queued messages and then discards the log.

Provenance: `source_suggested`. Kind: semantic. Confidence: low. Experiment: set the delay to 2
s. Two players send one message each in the same second. The second message shows 2 s after the
first. The item on the pause has the kind deviation (CHAT-DEV-003). At the tick rate 20, it
agrees with the reference.

---

## 6. Intentional deviations

### CHAT-DEV-001: The icon of a tag

- **Rule:** CHAT-LOG-005, steps 2 and 4.
- **Reference:** the client tests the icon rectangle on each line of a message with an icon,
  at the end of that line. The mouse at the end of a line that is not the last line draws the
  icon there. The client also shows the icon of a message when the mouse is over a line of
  the newer message below it, other than the last line of that message. The mouse over a line
  of the message other than its last line does not show its own icon.
- **Visible to the client:** yes. For a message of two or more lines, the icon shows or stays
  hidden for the wrong mouse position. The tooltip of the icon is the same.
- **Test:** a differential test ignores the icon `icon/chat_modified` and its tooltip at the
  end of a line that is not the last line of its message.

### CHAT-DEV-002: The input box counts characters

- **Rule:** CHAT-BOX-001 and CHAT-SEND-002, step 3. The chat differs from
  `client-edit-box.md`, EDIT-LEN-002, which counts the maximum length in code units.
- **Reference:** the input box holds at most 256 code units. A cut at the limit does not split a
  surrogate pair. The caret and the edit keys move by code units, and skip the second code unit
  of a pair.
- **Visible to the client:** yes, but only for text outside the Basic Multilingual Plane. The
  box holds up to 256 such characters. The client does not send a `chat` packet with more than
  256 code units, so a vanilla server never receives a text that it rejects.
- **Test:** a differential test of the input box uses only text inside the Basic Multilingual
  Plane.

### CHAT-DEV-003: The pause and the chat delay at a low tick rate

- **Rule:** CHAT-OPT-003, the item on the pause.
- **Reference:** each tick of the pause adds 50 ms to the time of the last shown message, at
  each tick rate. When the tick rate `r` is below 20, a tick is `1000 / r` ms. The pause then
  uses up the fraction `1 − r / 20` of its wall time from the delay. At the tick rate 10, a
  pause of 10 s uses up 5 s of the delay.
- **Reason:** a player expects that the pause does not use up the delay. The value 50 ms is the
  length of a tick only at the tick rate 20 and above.
- **Visible to the client:** yes, only in a local world with a tick rate below 20, a delay above
  0 and messages in the queue. After the pause, the next message of the queue shows later than
  in the reference.
- **Bug reference:** `none`.
- **Test:** a differential test of the chat delay pauses the game only at the tick rate 20 or
  more.

### CHAT-DEV-004: A deleted message in the queue of the chat delay

- **Rule:** CHAT-RECV-009, step 3.
- **Reference:** the client removes the message from the queue and adds no entry to its window. The
  server still has a pending entry for that message. The two windows are then different, and a later
  send of the player can fail with `multiplayer.disconnect.chat_validation_failed`.
- **Reason:** the deletion of a message must not disconnect the player.
- **Visible to the client:** yes, only on a server that sends `delete_chat` to a client with a chat
  delay above 0. The vanilla server sends no such packet.
- **Bug reference:** `none`.
- **Test:** a differential test sends `delete_chat` only with the chat delay 0.

---

## 7. Unresolved

- The wrap of a text component and the text of a translation with arguments
  have no specification. CHAT-LOG-001 and CHAT-RECV-004 depend on them. The font has one
  (`client-font.md`).
- CHAT-LOG-002: the chat scale 0 is allowed, and the option shows "OFF". The layout then
  divides by 0. Experiment: set "Chat Text Size" to 0, send a message and check that no line
  shows.
- CHAT-LOG-005: the gray indicator of `system_chat` messages. The source draws it for each
  message with a tag. Experiment: send a `system_chat` and look at the left edge of the closed
  chat.
- What each click event in the chat log does, with the confirmation screens for
  `run_command`, needs a separate specification.
- The broadcast of a `chat` on the server, with its chat type and its spam limit, has no rule.
  CHAT-CHK-003 states the checks before the broadcast.
- CHAT-SES-001, CHAT-SES-003 to CHAT-SES-006, CHAT-SEND-006, CHAT-CHK-004 with a chat session, and
  CHAT-RECV-007 to CHAT-RECV-010 need a recorded session with signed-in accounts. Their experiments
  are not run.
- CHAT-SES-004: the retry times after a failed request for the services keys are not known.
