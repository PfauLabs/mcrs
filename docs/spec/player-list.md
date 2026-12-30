# Player list: behavioural specification

| Field | Value |
|-------|-------|
| Packets | PLAY, clientbound: `player_info_update`, `player_info_remove`, `system_chat`, `add_entity`, `remove_entities`, `tab_list`, `keep_alive`; serverbound: `client_information`, `keep_alive` |

Version: see `assets/minecraft/version.json`. Source of the packet ids:
`assets/mcrs/reports/packets.json`.

This document states which players each client holds in its player list, and when the server
adds, changes and removes an entry. It states the order of an entry against the join message,
the leave message and the spawn of the player entity. It also states the unlisted player, which is
an extension of mcrs. Section 8 states the extension rules for the changes that a plugin makes to the list.
It does not state the overlay of the client, the chat session or the game
mode command. It does not prescribe an architecture.

## 0. Conventions

### 0.1 Terms

- **Online player**, **player list**: as `command-list.md`, section 0, defines them. The player
  list holds the online players of every dimension.
- **Entry**: the data that a client holds for one UUID after it receives the action "add
  player" for that UUID. Section 2 lists its fields.
- **Join**: the moment when a player becomes an online player.
- **Joiner**: the player of a join.
- **Departure**: as `command-kick.md`, section 0, defines it.
- **Receiver**: an online player whose client receives a packet.
- **Spawn bundle**: as `entity-tracking.md` defines it (TRK-SPN-001).
- **Hat bit**: the bit `0x40` of the model customisation in `client_information`.
- **Latency period**: the interval between two latency packets of PLIST-LAT-001.
- **Unlisted player**: an online player with the mark of PLIST-UNL-001. Each other online player
  is a **listed player**.
- **Full entry**: the data of one player in a `player_info_update` with the eight actions of
  PLIST-ENT-001.
- **Profile-only entry**: a `player_info_update` with only the action "add player" and one
  player.
- Provenance labels: `registry.md`, section 0.3. ID prefix: `PLIST`. The experiments are in
  section 9.

Sections 1 to 6 state the rules for listed players. Section 7 states each difference for an
unlisted player. Section 8 states each difference for the input of a plugin.

---

## 1. Scope

### PLIST-SCP-001: Every online player is in the list of every client

- **Behavior:** the client of each online player holds one entry for each player of the player
  list. Its own entry is one of them. The dimension of the receiver and the dimension of the
  player have no effect.
- **Postconditions:**
  - The server sends an entry only for an online player. A mob, an item or any other entity that
    is not an online player gets no entry.
  - The field "listed" of each entry is true. The server sends no entry that is not listed.
  - A dimension change and a respawn change no entry (`dimension-change.md`, DIM-CHG-006;
    `player-death.md`, PLD-RST-001 and PLD-NET-005).

Provenance: `source_suggested_black_box_confirmed` (experiment PLIST-E1). Kind: semantic.
Confidence: high.

### PLIST-SCP-002: No limit on the count of entries

- **Behavior:** the server sends the entry of each online player to each receiver. It has no
  limit on the count of entries, and it does not select entries by distance. The player limit
  of `command-list.md` limits only the count of online players.

Provenance: `source_suggested_black_box_confirmed` (experiment PLIST-E2). Kind: semantic.
Confidence: high.

### PLIST-SCP-003: No header and no footer

- **Behavior:** the server sends no `tab_list` packet. The header and the footer of the player
  list overlay stay empty.

Provenance: `source_suggested_black_box_confirmed` (experiments PLIST-E1, PLIST-E2, PLIST-E4 and
PLIST-E5). Kind: semantic. Confidence: high.

---

## 2. The entry

### PLIST-ENT-001: The actions of `player_info_update`

`player_info_update` carries a set of actions and a list of entries. The set is one byte. Bit `i`
is the action with the id `i`. Each entry is a UUID, then one field for each action of the set,
in the order of the ids.

| Id | Action | Field | Value that the server sends |
|----|--------|-------|-----------------------------|
| 0 | add player | name: String (16); properties: a VarInt count (at most 16), then for each property a name (String 64), a value (String 32767) and an Optional signature (String 1024) | the name and the properties of the profile of the player |
| 1 | initialize chat | Optional chat session data | the chat session of the player (`client-chat.md`, CHAT-SES-002), or absent |
| 2 | game mode | VarInt | the id of the game mode of the player |
| 3 | listed | Boolean | true |
| 4 | latency | VarInt | the latency of PLIST-LAT-002, in milliseconds |
| 5 | display name | Optional Text component | absent |
| 6 | list order | VarInt | 0 |
| 7 | hat | Boolean | the hat bit of the last `client_information` of the player |

`player_info_remove` carries a VarInt count, then that number of UUIDs.

- **Behavior:** the fields "listed", "display name" and "list order" have the values of the table
  in every packet. The server sends no change of them, with one exception: the field "listed" at
  a change of the mark (PLIST-UNL-004).
- **Edge cases:**
  - Before the player sends a `client_information`, the hat field is false.
  - The order of the entries in one packet is unspecified.

Provenance: `source_suggested_black_box_confirmed` (experiment PLIST-E1: the entries of the bots
have the hat false, and the entry of the vanilla client has the hat true). Kind: wire for the
table; semantic for the values. Confidence: high.

---

## 3. Join

### PLIST-JOIN-001: Packets to the other online players at a join

- **Behavior:** at a join, each other online player receives these packets, in this order, in
  every dimension:
  1. `system_chat` with the join message of PLIST-JOIN-003. The overlay flag is false.
  2. `player_info_update` with the eight actions of PLIST-ENT-001 and one entry: the entry of
     the joiner.
- **Postconditions:**
  - A receiver gets the entry of the joiner before any `add_entity` of the joiner.
  - A receiver in range of the joiner gets the spawn bundle of the joiner after the entry, as
    for each entity that comes into its range (`entity-tracking.md`, TRK-SPN-001).

Provenance: `source_suggested_black_box_confirmed` (experiment PLIST-E1: `Obs` in the Nether gets
the join message and the entry of `Recorder`, `Bot` and `Tmp`). Kind: semantic; wire for the
actions. Confidence: high.

### PLIST-JOIN-002: Packets to the joiner

- **Behavior:** after the `login` packet, the joiner receives `player_info_update` with the
  eight actions of PLIST-ENT-001. The entries are those of every online player, the entry of the
  joiner included.
- **Postconditions:**
  - The joiner gets the entry of each online player before any `add_entity` of that player.
  - The joiner gets no join message for its own join (`client-hotbar.md`, CHB-HUD-003).
- **Edge cases:** the server can put the entries in one packet or in more than one. The vanilla
  client accepts each split.

Provenance: `source_suggested_black_box_confirmed` (experiment PLIST-E1: `Bot` gets the entries of
`Obs` and `Recorder`, then its own entry, then `add_entity` of `Recorder`). Kind: semantic; wire
for the actions; unspecified for the split. Confidence: high.

### PLIST-JOIN-003: The join message

- **Behavior:** the join message is a translation in the colour `yellow`:
  - `multiplayer.player.joined`, "%s joined the game", with the display name of the joiner as
    its argument;
  - `multiplayer.player.joined.renamed`, "%s (formerly known as %s) joined the game", when the
    profile cache of the server holds another name for the UUID of the joiner. The arguments are
    the display name of the joiner and the old name. The comparison of the two names ignores
    ASCII case.
- **Postconditions:** the server console gets the text of the message (`server-console.md`).

Provenance: `source_suggested_black_box_confirmed` (experiment PLIST-E4). Kind: semantic.
Confidence: high.

### PLIST-JOIN-004: The vanilla client needs the entry before the spawn

- **Behavior:** when the vanilla client receives `add_entity` with the type `minecraft:player`
  and a UUID that has no entry, it adds no entity. The player does not appear.
- **Postconditions:** when the client receives `player_info_update` without the action "add
  player" for a UUID that has no entry, it ignores that entry.
- **Edge cases:** the check of a `player_chat` uses every entry of the client (`client-chat.md`,
  CHAT-RECV-002, step 2). A sender with an entry passes that step, also when the sender is in
  another dimension.

Provenance: `black_box_confirmed` (experiment PLIST-E3: the client logs a warning for the first
`add_entity` and for the update, and no warning for the second `add_entity`; experiment
PLIST-E1: the messages of `Bot` show with no `chat.validation_error`). Kind: client agreement.
Confidence: high.

---

## 4. Updates

### PLIST-UPD-001: An update goes to every online player

- **Behavior:** the server sends each update of an entry to every online player, in every
  dimension. The player of the entry is a receiver too.

| Event | Packet |
|-------|--------|
| The player sends `chat_session_update` | `player_info_update` with the action "initialize chat" (`client-chat.md`, CHAT-SES-002) |
| The game mode of the player changes | `player_info_update` with the action "game mode" (`command-gamemode.md`, CMD-GM-003) |
| The hat bit of the player changes | `player_info_update` with the action "hat" (PLIST-UPD-002) |
| A latency period ends | `player_info_update` with the action "latency" (PLIST-LAT-001) |

- **Postconditions:** no other event sends `player_info_update`, except the join of
  PLIST-JOIN-001 and PLIST-JOIN-002.

Provenance: `source_suggested_black_box_confirmed` (experiment PLIST-E1: `Obs` in the Nether gets
the game mode, the hat and the latency of `Bot` in the End, and no update for the move of `Bot`
to the End). The row "initialize chat" keeps the provenance of CHAT-SES-002. Kind: semantic.
Confidence: high.

### PLIST-UPD-002: The hat

- **Behavior:** when a `client_information` in the play state changes the hat bit of the
  player, every online player receives `player_info_update` with the action "hat" and the entry
  of that player. The field is the new hat bit.
- **Edge cases:** a `client_information` that does not change the hat bit sends no update, also
  when it changes another bit of the model customisation.

Provenance: `source_suggested_black_box_confirmed` (experiment PLIST-E1: three
`client_information` packets of `Bot` give two updates). Kind: semantic. Confidence: high.

---

## 5. Latency

### PLIST-LAT-001: The latency period

- **Behavior:** at the end of each latency period, the server sends `player_info_update` with
  only the action "latency" to every online player. The packet has one entry for each online
  player. The latency period is one counter for the whole server, not one for each player.
- **Postconditions:**
  - The latency period is at least 600 ticks and at most 601 ticks.
  - A join and a departure do not start the latency period again.

mcrs deviates: PLIST-DEV-001.

Provenance: `source_suggested_black_box_confirmed` (experiments PLIST-E1 and PLIST-E2: the packets
come about 30 seconds apart, with joins and departures between them). Kind: semantic for the
packet; unspecified for the exact length of the latency period inside the bound, and for the tick
at which the first latency period starts. Confidence: high.

### PLIST-LAT-002: The latency value

- **Inputs:** the round trip of each `keep_alive` that the client answers in the play state, in
  milliseconds.
- **Behavior:** the latency of a player starts at 0. At each answer, the new
  latency is (3 × the old latency + the round trip) / 4, rounded down.
- **Postconditions:** the entry of a join and each packet of PLIST-LAT-001 carry the latency at
  the time of the packet.

mcrs deviates from the postcondition: PLIST-DEV-001.

Provenance: `source_suggested_black_box_confirmed` (experiment PLIST-E2: with round trips of about
205 ms, `Obs` has the latency 52 after one answer and 119 after three). Kind: semantic for the
play state; unspecified for the answers in the configuration state.
Confidence: high.

---

## 6. Departure

### PLIST-DEP-001: The departure for each cause

- **Behavior:** each disconnect of an online player gives the departure of `command-kick.md`,
  KICK-005, whatever its cause. A quit of the client, a kick, a duplicate login and the stop of
  the server are such causes.
- **Postconditions:**
  - Each other online player, in every dimension, receives the leave message and
    `player_info_remove` with the UUID of the player.
  - A receiver gets `remove_entities` for the player only when it tracks the player entity. A
    receiver in another dimension gets only the leave message and `player_info_remove`.
  - PLIST-DEP-002 states the order of `remove_entities` and `player_info_remove`.
  - At a duplicate login, the departure of the old connection comes before the join of the new
    connection. Each receiver gets `player_info_remove` for the UUID, then the join message and
    the new entry for the same UUID.

Provenance: `source_suggested_black_box_confirmed` (experiment PLIST-E1: the quit of `Tmp` and the
stop of the server; `command-kick.md`, experiments KICK-E1 and KICK-E2; `command-stop.md`,
experiment STOP-E1; experiment PLIST-E5: the duplicate login). Kind: semantic. Confidence: high.

### PLIST-DEP-002: The order of the two removals

- **Behavior:** at a departure, the server can send `remove_entities` and `player_info_remove` in
  either order. The vanilla server sends `remove_entities` first.
- **Postconditions:**
  - The server sends both packets at most 20 ticks after the departure, while the connection
    accepts data. Thus no client shows a player for more than one second after its departure.
  - On each connection, every `player_chat` of the player comes before `player_info_remove`. After
    it, the client shows `chat.validation_error` in place of the message (`client-chat.md`,
    CHAT-RECV-002, step 2).
  - When the same UUID joins again, `player_info_remove` comes before the new entry on each
    connection. In the other order, the client removes the new entry.
  - When the same UUID joins again, `remove_entities` of the old player entity comes before
    `add_entity` of the new player entity. In the other order, the client does not add the new
    entity, and the player does not appear.
- **Edge cases:** these cases occur only when `player_info_remove` comes first.
  - The client keeps the player entity until `remove_entities`. The entity keeps its skin, its
    name plate, its vehicle and its passengers, and the packets for its id still have their
    effect. A client whose camera or vehicle is this entity keeps its view.
  - When `add_entity` comes after `player_info_remove`, the client adds no entity
    (PLIST-JOIN-004). It ignores the other packets of the spawn bundle and the later
    `remove_entities`.
  - When `add_entity` of the old player entity comes after the new entry of the same UUID, the
    client adds the old entity. The later `remove_entities` removes it.
  - When `player_info_remove` comes before the client draws the entity for the first time, the
    entity has a default skin until `remove_entities`.

Provenance: `source_suggested_black_box_confirmed` (`command-stop.md`, experiment STOP-E1: the
order of the vanilla server; experiment PLIST-E6: the order against a new `add_entity`, and the
edge cases). The rule for `player_chat` keeps the provenance of CHAT-RECV-002. The bound of 20 ticks
is `design`. Kind: client agreement for the order against `player_chat`, the new entry and the new
`add_entity`; unspecified for the order of the two packets and for the tick inside the bound.
Confidence: high.

---

## 7. Unlisted players

The rules of this section are an extension of mcrs. The game has no unlisted player. With no
mark, the server sends exactly the packets of sections 1 to 6.

### PLIST-UNL-001: The mark

- **Inputs:** a plugin gives a player a reason to be unlisted, or removes its reason. It can do
  this in each tick from the join to the departure. A player has the mark while it has at least one
  reason of a plugin. The removal of one reason does not remove the reasons of other plugins.
- **Behavior:** a player with the mark is an unlisted player. The server itself never adds a
  reason, and it removes one only at a dimension change, as the postconditions state.
- **Postconditions:**
  - The reasons stay with the player at a respawn and at a dimension change. These two events
    change no entry.
  - After a dimension change, the player has exactly the reasons that it had before. A reason that
    a plugin adds during the arrival does not stay when the player did not have it.
  - The save of the player does not hold the reasons. A new join starts with no reason.
  - The mark changes only the packets of this section. It does not select who sees the player
    entity, and it does not change the join message, the leave message or the `list` command.
  - A mark that comes and goes in one tick has the result of its state at the end of the tick.

Provenance: `design`. Reason: a server with many players in one place shows only some of them, and
it does not send the profiles of the others. Observer: a user of the library, and the player list
of the vanilla client. Kind: semantic. Confidence: high.

### PLIST-UNL-002: Only the own client lists an unlisted player

- **Behavior:** while a player is unlisted, its own client is the only client that lists it.
- **Postconditions:**

| Rule | Entry of the unlisted player at its own client | Entry at the other clients |
|------|------------------------------------------------|----------------------------|
| PLIST-JOIN-001: the player joins | — | no packet |
| PLIST-JOIN-002: a receiver joins | the full entry, with "listed" true | the packet has no entry of the unlisted player |
| PLIST-UPD-001: the chat session, the game mode or the hat changes | the update | no packet |
| PLIST-LAT-001: a latency period ends | in the packet | not in the packet |

- **Edge cases:**
  - The unlisted player is a receiver as each other online player. Its client gets the entries
    and the updates of all listed players.
  - The latency of the unlisted player can go to its own client in a second packet.
  - A player that is unlisted at the end of the tick of its join sends no entry to the others.
    They get only the join message.

Provenance: `design`. Reason: the client writes a warning in its log for each update of a UUID that
has no entry (PLIST-JOIN-004), and the server does not know which other clients have one. The own
client needs its own entry for its game mode and its skin. Kind: semantic. Confidence: high.

### PLIST-UNL-003: The profile-only entry comes with each spawn

- **Behavior:** immediately before each `add_entity` of an unlisted player, the receiver gets the
  profile-only entry of that player. The name and the properties are those of PLIST-ENT-001. The
  two packets are parts of one spawn: no other packet of the server comes between them, and the
  server sends the two or none.
- **Postconditions:**
  - When the client has no entry for the UUID, it adds one that is not listed. The player
    appears with its skin and its name plate.
  - When the client has an entry for the UUID, the packet changes nothing. A listed entry stays
    listed and keeps its values.
  - The packet has no field "listed". The server does not send "listed" false with the profile:
    when such a packet comes after the full entry, the client removes a listed player from its list.
  - A receiver that does not see the unlisted player gets no profile of it.
- **Edge cases:**
  - The rule applies to each spawn: when the player comes into range again, after a respawn, and
    after the receiver or the player changes the dimension. The server does not need to know
    whether the client already has the entry.
  - The server can send an `add_entity` of a listed player with no profile-only entry only to a
    receiver to which it sent the full entry first.
  - The client uses survival mode for a player whose entry has no game mode. Thus a receiver in
    spectator mode sees an unlisted spectator with a translucent body. It sees only the head of
    a listed spectator.

Provenance: `design` for the choice of the action; `black_box_confirmed` for the results in the
client (experiment PLIST-E7). Reason: a full entry and a profile-only entry give the same result in
each order. Thus the packets of an entity can wait behind the packets of the list. Kind:
client agreement. Confidence: high.

### PLIST-UNL-004: The change of the mark

- **Behavior:** at the end of the tick in which the mark of an online player changes, each other
  online player gets one packet:

| Change | Packet |
|--------|--------|
| the player becomes unlisted | `player_info_update` with the actions "game mode" (survival) and "listed" (false) |
| the player becomes listed | the full entry, with the values at the time of the packet |

- **Postconditions:**
  - The own client of the player gets no packet.
  - When the player becomes unlisted, its entry stays in the clients that have it. An
    `add_entity` of the player that comes later still adds the entity. The server does not send
    `player_info_remove`: with no entry, the client drops such an `add_entity`.
  - When the player becomes unlisted, its entry in each client has survival mode, as after
    PLIST-UNL-003. Without this, a client that holds spectator mode continues to draw only the head
    after the unlisted player leaves spectator mode.
  - When the player becomes listed, the full entry comes before each packet that needs it: the
    first `player_chat` of the player and the first `add_entity` with no profile-only entry.
  - The entity of the player does not change. It keeps its skin and its name plate.
- **Edge cases:**
  - A change in the tick of the join: the join uses the state at the end of the tick. The other
    players get either one full entry or none.
  - A change in the tick of the departure: the departure comes last. The other players get no
    entry for this player after its `player_info_remove`.
  - A receiver that joins in the tick of the change gets the list with the new state. A second
    full entry for the same player changes nothing.

Provenance: `design` for the packets; `black_box_confirmed` for the results in the client
(experiment PLIST-E7). Kind: client agreement. Confidence: high.

### PLIST-UNL-005: Only the departure removes the entry

- **Behavior:** at the departure of an unlisted player, each other online player gets
  `player_info_remove`, as PLIST-DEP-001 states. No other event sends it.
- **Postconditions:**
  - When an unlisted player goes out of range of a receiver or is hidden from it, the receiver
    gets only `remove_entities`. The entry stays and is not listed.
  - A client that has no entry for the UUID ignores the packet and logs no warning.
- **Edge cases:**
  - The client offers the name of each entry in the suggestions of a command, also when the entry
    is not listed. Thus a client that saw an unlisted player can suggest its name until the
    departure.
  - A spawn of PLIST-UNL-003 can come after `player_info_remove`. The client then keeps an entry
    that is not listed after `remove_entities`. When the same UUID joins again, this client shows
    the old name and the old skin until the next `player_info_remove`. This is permitted.

Provenance: `design` for the receivers; `black_box_confirmed` for the results in the client
(experiment PLIST-E7). Reason: a removal that waits with the packets of the entity can come after a
new full entry of the same UUID. The client then loses a listed player. Kind: client agreement.
Confidence: high.

### PLIST-UNL-006: The order of the two groups of packets

- **Behavior:** the entity packets of an unlisted player are a group: the profile-only entry,
  `add_entity`, the updates and `remove_entities`. The packets of PLIST-UNL-004 and
  PLIST-UNL-005 are a second group. On each connection, the server keeps the order inside each
  group. The order between the two groups is free.
- **Postconditions:** the table gives the worst order for each case. In each row, the client
  shows the player entity when it must, and its list has only the listed players.

| Case | Packets that the client gets, in the worst order | Result |
|------|--------------------------------------------------|--------|
| A player becomes listed while its spawn waits | full entry; profile-only entry; `add_entity` | The player is listed and appears with its skin. |
| A player becomes unlisted while its spawn waits | "listed" false; `add_entity` | The player is not listed and appears with its skin. |
| A player becomes unlisted, then a receiver sees it | "listed" false; profile-only entry; `add_entity` | As the row above. |
| A visible player becomes unlisted, then listed | "listed" false; full entry | The player is listed, and its entity does not change. |
| An unlisted player leaves while its spawn waits | `player_info_remove`; profile-only entry; `add_entity`; `remove_entities` | The player appears for a moment. An entry that is not listed stays (PLIST-UNL-005). |
| The same UUID joins again as a listed player | `player_info_remove`; full entry; profile-only entry and `add_entity` of the old entity; `remove_entities`; `add_entity` of the new entity | The player is listed and appears. |
| The same UUID was listed and joins again as an unlisted player | `player_info_remove`; `add_entity` of the old entity; `remove_entities`; profile-only entry; `add_entity` of the new entity | The client drops the old `add_entity`. The new entity appears and is not listed. |
| The same UUID joins again and is unlisted both times | `player_info_remove`; the spawn and the removal of the old entity; profile-only entry; `add_entity` of the new entity | The new entity appears and is not listed. It can have the old name and the old skin (PLIST-UNL-005). |
| The receiver changes the dimension | `respawn`; later the spawn of each unlisted player in range | The entries stay. Each player appears. |
| A visible unlisted player respawns | `remove_entities`; profile-only entry; `add_entity` | The player appears again with its skin and is not listed. |

Provenance: `design` for the freedom of the order; `black_box_confirmed` for the results in the
client (experiments PLIST-E6 and PLIST-E7; `dimension-change.md`, DIM-CHG-006, for the row of the
dimension). Kind: client agreement; unspecified for the order between the groups. Confidence: high.

### PLIST-UNL-007: The chat of an unlisted player

- **Behavior:** a message that the server sends as `player_chat` for a listed sender goes out as
  `disguised_chat` for an unlisted sender. It has the same chat type, sender name, target name
  and content. The receivers are the same, the sender included.
- **Postconditions:** each receiver shows the message with the tag "system" (`client-chat.md`,
  CHAT-RECV-003). No receiver shows `chat.validation_error`.

Provenance: `design`. Reason: a client shows an error for a `player_chat` from a sender with no
entry (`client-chat.md`, CHAT-RECV-002, step 2). Kind: semantic. Confidence: high.

---

## 8. Plugin changes to the list

The rules of this section are an extension of mcrs. A plugin gives lists, looks, headers and
reasons. With no such input, the server sends exactly the packets of sections 1 to 7, with the
deviations of section 10.

The terms of this section are these:

- **List**: a sequence of children that a plugin gives. The children give the rows from top to
  bottom.
- **Child**: a text, one player, a set of players or a column.
- **Viewer**: an online player whose client shows a list.
- **Row**: one listed entry of a viewer.
- **Reason**: the cause of a plugin for a hidden player or an unlisted player (PLIST-UNL-001).
- **Sight**: the reasons that a viewer can see through.
- **Look**: the name, the prefix, the order, the latency, the skin and the game mode of a row.

### PLIST-LST-001: The list of a viewer

- **Behavior:** a viewer has exactly one list. It is the first list that exists in this table.

| Priority | List |
|----------|------|
| 1 | the list that a plugin gives to the viewer in its dimension |
| 2 | the list that a plugin gives to the session of the viewer |
| 3 | the default list of the dimension |
| 4 | the default list of the server |
| 5 | the list of sections 1 to 7 |

- **Postconditions:**
  - A list of a dimension ends for a viewer that leaves that dimension.
  - When a plugin removes a list, each viewer of it gets its next list. The client does not get an
    empty list between the two.
  - The server sends only the difference between the rows that the client holds and the new rows.

Provenance: `design`. Reason: a server without a plugin list keeps the list of the game. Kind:
semantic. Confidence: high.

### PLIST-LST-002: The rows of a child

- **Behavior:**

| Child | Rows |
|-------|------|
| a text | one row that is not the row of a player |
| one player | the row of that player, in any dimension |
| the set "everyone" | one row for each online player |
| the set "dimension" | one row for each online player in the dimension of the list |
| the set "viewers" | one row for each player whose list is this list |

- **Edge cases:**
  - A child for one player with a name gives a row with that name when the player is not online.
    Without a name, it gives no row.
  - A list of the server is in no dimension. Its set "dimension" gives no row.
  - A child can have one viewer. Only that viewer gets its rows. A column with one viewer has the
    same effect on each of its rows.
  - When a child and its column name two different viewers, no client gets the rows.
  - A child for one viewer ends when that viewer leaves.

Provenance: `design`. Kind: semantic. Confidence: high.

### PLIST-LST-003: Columns

- **Behavior:** a list has columns or rows. A list has at most four columns. The server makes all
  columns equal in height with blank rows.
- **Postconditions:**
  - The server cuts a column at 20 rows.
  - With two columns, the height is at least 11. With three columns, it is at least 14. With four
    columns, it is at least 16. Thus the client makes the same number of columns (CPL-FILL-002).
  - A column for one viewer (PLIST-LST-002) stays for all viewers. Only its rows are for that
    viewer.
- **Edge cases:**
  - A list with a column does not show its other children.
  - A list does not show the fifth column and the columns after it.
  - A list with no column has no blank row. The client draws at most 80 rows (CPL-FILL-001).

Provenance: `design`. Reason: the client has no columns of its own. Kind: semantic; client
agreement for the heights. Confidence: high.

### PLIST-LST-004: The order of the players of a set

- **Behavior:** the players of one set are in this order:
  1. the larger order of the look is higher;
  2. a player in spectator mode is after each other player;
  3. the profile name, without regard to case.
- **Postconditions:** the rows of a list keep the order of its children. The server sets the
  list order of each row for this.
- **Edge cases:** a set can have a limit of `n`. It shows the first `n` players that are not
  hidden. A viewer that sees a hidden player above the cut gets the row of that player in
  addition.

Provenance: `design`. The order of equal rows of the client is CPL-ORD-001. Kind: semantic.
Confidence: high.

### PLIST-LST-005: The sight of a hidden player

- **Behavior:** a viewer gets the row of a hidden or unlisted player only when its sight has each
  reason of that player. A player always sees its own row.
- **Postconditions:**
  - When a plugin removes its reason, the reasons of other plugins stay.
  - A child for a hidden player gives no row to the other viewers, also with a name.
  - The join message and the leave message of a hidden player go to all online players.
- **Edge cases:** the player entity does not follow the sight. A reason that hides the player
  hides its entity from all other players.

Provenance: `design`. Kind: semantic. Confidence: high.

### PLIST-LOOK-001: The look of a row

- **Behavior:** a plugin gives a look to a player or to a child. The value of the child applies
  before the value of the player. The value of the player applies before the profile.
- **Postconditions:**
  - A look on a player applies in each list. A look on a child applies only to the rows of that
    child.
  - A row name with a prefix is the prefix and then the name.
  - A change of a look sends only the changed actions of `player_info_update`, when the entry
    stays.

Provenance: `design`. Kind: semantic. Confidence: high.

### PLIST-LOOK-002: The latency of a row

- **Behavior:** a row of a player has the latency of PLIST-LAT-002, or the latency of its look.
- **Postconditions:**
  - A text row has the latency of the look of its child, or 0.
  - A blank row has the latency of its column, then the latency of the list, then 0.

Provenance: `design`. Kind: semantic. Confidence: high.

### PLIST-LOOK-003: The game mode of a row

- **Behavior:** the game mode of a look changes only the row. It does not change the game mode that
  a client uses for a player entity or for itself.
- **Postconditions:** the entry of the own player of a client always has the real game mode.

Provenance: `design`. Reason: a client draws entities and limits its own actions by the game mode
of an entry. Kind: client agreement. Confidence: high.

### PLIST-HDR-001: The header and the footer

- **Behavior:** a plugin gives a header and a footer to a list or to a viewer. The value of the
  viewer applies before the value of the list. The header and the footer are independent.
- **Postconditions:**
  - When one of the two changes for a viewer, its client gets one `tab_list` with both texts.
  - A text that does not exist is an empty text.

Provenance: `design`. This rule changes PLIST-SCP-003 only when a plugin gives a text. Kind:
semantic. Confidence: high.

### PLIST-ENY-001: The entry of a player without a row

- **Behavior:** a client holds the entry of each online player that is not hidden from it. When
  its list gives no row to such a player, the entry is not listed.
- **Postconditions:**
  - The entry has the name and the skin of the profile.
  - The entry has the game mode survival. The own entry of a client has its real game mode.

Provenance: `design`. Reason: the client needs the entry to draw the player entity
(PLIST-JOIN-004). Survival mode is the rule of PLIST-UNL-004. Kind: client agreement.
Confidence: high.

### PLIST-ENY-002: One UUID has one row

- **Behavior:** the first row of a player in a list uses the entry of that player. Each other row
  of the player, and each text row, uses an entry with a UUID that the server makes.
- **Postconditions:**
  - An entry with a made UUID has an empty profile name. Thus the client does not suggest it.
  - A row with another skin or another game mode than the player uses a made UUID. The entry of
    the player then stays not listed.

Provenance: `design`. Reason: the entry of a player must tell the truth about its skin and its
game mode. Kind: client agreement. Confidence: high.

---

## 9. Experiments

Each experiment runs on the vanilla dedicated server of the game version of this document, in
offline mode, with the inputs of `tools/vanilla-server/experiments/player-list/`.

| Id | Steps | Observed result | Rules |
|----|-------|-----------------|-------|
| PLIST-E1 | Run `run.sh OUT dimensions`. `Obs` waits in the Nether, and the vanilla client `Recorder` joins in the Overworld. `Bot` joins, moves to the End and sends `hi`, `say hey`, `msg Recorder psst` and three `client_information` packets. `Recorder` sends `hello` and `/msg Bot hey`. The console sets `Bot` to spectator mode. `Tmp` joins and quits. The server stops after 90 seconds. | `Obs` gets, for `Recorder`, `Bot` and `Tmp`, the join message and then one entry with eight actions: listed true, no display name, list order 0. The hat is true only for `Recorder`. `Obs` gets `player_chat` from `Bot` and from `Recorder`, two hat updates and one game mode update for `Bot`, and a latency packet with all players each 30.05 seconds. For `Tmp`, `Obs` gets the leave message and `player_info_remove`, and no `remove_entities`. `Bot` gets the entries of `Obs` and `Recorder`, then its own entry, then `add_entity` of `Recorder`. The client of `Recorder` shows `<Bot> hi` with no `chat.validation_error`. No capture has `tab_list`. | PLIST-SCP-001, PLIST-SCP-003, PLIST-ENT-001, PLIST-JOIN-001, PLIST-JOIN-002, PLIST-JOIN-004, PLIST-UPD-001, PLIST-UPD-002, PLIST-LAT-001, PLIST-DEP-001 |
| PLIST-E2 | Run `run.sh OUT cap`. `Obs` waits in the Nether and answers each `keep_alive` 200 ms late. 85 bots join in the Overworld, with a player limit of 100. | The last bot gets 86 entries. `Obs` gets 85 join messages and a latency packet with 86 entries. The latency of `Obs` is 52, then 119. | PLIST-SCP-002, PLIST-SCP-003, PLIST-LAT-001, PLIST-LAT-002 |
| PLIST-E3 | Run the vanilla client through the injector with `inject-entry.txt`. Inject `add_entity` of a player with an unknown UUID. Then inject an entry and `add_entity` for a second UUID. Then inject a game mode update for a third, unknown UUID. | The client logs a warning for the first `add_entity` and for the update. It logs no warning for the second `add_entity`. | PLIST-JOIN-004 |
| PLIST-E4 | Run `run.sh OUT renamed`. The profile cache holds `OldBot` for the UUID of `Bot`, and `TMP` for the UUID of `Tmp`. `Obs` joins, then `Bot`, then `Tmp`. | `Obs` gets `multiplayer.player.joined.renamed` for `Bot` and `multiplayer.player.joined` for `Tmp`, in yellow. | PLIST-JOIN-003 |
| PLIST-E5 | Run `run.sh OUT duplicate`. `Obs` waits in the Nether. `Bot` joins. 3 seconds later, a second bot with the name `Bot` joins. | `Obs` gets the leave message and `player_info_remove` for the first `Bot`, then the join message and a new entry with the same UUID. No capture of PLIST-E2, PLIST-E4 and PLIST-E5 has `tab_list`. | PLIST-SCP-003, PLIST-DEP-001 |
| PLIST-E6 | Run the vanilla client through the injector with `inject-departure.txt`. Inject the entry and the entity of a player with a skin. Inject `player_info_remove`, and 3 seconds later `remove_entities`. Do this for a player that rides a pig, a player that carries a pig, a player that is the camera of the client, and a player that carries the client. Inject the spawn bundle of a player with no entry, then `remove_entities` for its id. Inject the entry and the entity of a UUID again after a removal. Do this with `remove_entities` before the new `add_entity`, with an old `add_entity` after the new entry, and with the new `add_entity` before the old `remove_entities`. | The connection stays open. Between the two removals, the player on the pig keeps its skin, its name plate and its vehicle, and its head turns with `rotate_head`. The player that carries the pig keeps its skin and its passenger. The view of the client does not change while the camera or the vehicle of the client has no entry. The client logs no warning for these packets. Each player entity goes at `remove_entities`. For the player with no entry, the client logs warnings for `add_entity` and `set_passengers`, and none for `remove_entities`. After each join of the same UUID with the old `remove_entities` first, the client shows one player with its skin. With the new `add_entity` first, the client logs a warning for the UUID, and no player shows after the old `remove_entities`. A player whose spawn and `player_info_remove` come together has a default skin. | PLIST-DEP-002, PLIST-JOIN-004 |
| PLIST-E7 | Run the vanilla client through the injector with `inject-unlisted.txt`. Inject the profile-only entry and the entity of a player with a skin, then its full entry. Inject a full entry and then a late profile-only entry with another name. Do the same with a late full entry that has "listed" false. Inject the packet for a player that becomes unlisted, before the `add_entity` of one player and after the `add_entity` of two others. Inject a respawn of an unlisted player. Inject `player_info_remove` for a UUID with no entry, then the spawn and the removal of the entity for that UUID, then a full entry with a new name. Inject an update of "listed" for an unknown UUID. Inject the full entry of a player in spectator mode, its entity and the packet for a player that becomes unlisted. Show an invisible player in spectator mode to a client in spectator mode, with and without the game mode in its entry. Hold the key of the player list and read the list after each step. | The connection stays open. With only the profile-only entry, the player appears with its skin and its name plate, and the list does not show it. The full entry adds it to the list, and the entity does not change. The late profile-only entry changes nothing: the list keeps the name of the full entry, and the entity has the skin. The late full entry with "listed" false removes the player from the list. After the packet for an unlisted player, the list does not show the three players. The two entities keep their skins, and the later `add_entity` adds the third with its skin. The respawn shows the player again, with its skin and not in the list. The removal of the UUID with no entry gives no warning. The later spawn leaves an entry that the list does not show, and `/msg` suggests its name and the names of the unlisted players. The full entry with the new name puts the old name in the list. After one more `player_info_remove` and the same full entry, the list shows the new name. The client logs a warning for the update of the unknown UUID, and the list does not change. The client draws only the head of the player in spectator mode, and the full body after the packet for an unlisted player. The client in spectator mode draws a translucent full body with the profile-only entry, and only a translucent head after the entry gets spectator mode. | PLIST-UNL-003, PLIST-UNL-004, PLIST-UNL-005, PLIST-UNL-006, PLIST-JOIN-004 |

---

## 10. Intentional deviations

### PLIST-DEV-001: The latency entries of the players go out in different ticks

- **Rule**: PLIST-LAT-001, PLIST-LAT-002.
- **Reference**: one tick of each latency period sends the latency of all online players to all
  online players.
- **Behavior of mcrs**:
  - The **shown latency** of a player is the last latency that the server sent for that player. At
    the join, it is the latency at that time.
  - Each entry with a measured latency has the shown latency. Thus a joiner and an older client
    show the same latency.
  - Each player has its own turn, one time in 600 ticks. The UUID of the player selects the tick of
    the turn. The time of the join has no effect on it.
  - At the turn, the server compares the latency with the shown latency. When they are different,
    the latency becomes the shown latency, and the server sends the entry of that player.
  - With more than 256 online players, the turn compares only the latency icons of the two values
    (CPL-ROW-003 of `client-player-list.md`). The entry still has the latency in milliseconds.
  - The first answer of a player gives that player one more turn. One tick has at most 16 such
    turns, and the other turns wait for the next ticks.
- **Reason**: the packet of the reference has `N` entries and goes to `N` clients in one tick. The
  size of that tick grows with the square of the count of players. A turn that starts at the join
  does not prevent this, because a mass join gives the same turn to all its players.
  The vanilla client shows only the icon, so a large server does not send a change of the
  milliseconds alone.
- **Visible to the client**: yes. The latency icons change at different times. The client gets no
  entry for a latency that did not change. With more than 256 online players, a client that shows
  the milliseconds can show an old value with the same icon.
- **Bug reference**: none.
- **Test**: a differential test compares the last latency of each player after 600 ticks with a
  constant latency, and at most 256 online players. It does not compare the ticks or the count of the packets.

---

## 11. Unresolved

None.
