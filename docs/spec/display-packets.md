# Title, team, map and boss bar packets: behavioural specification

Version: see `assets/minecraft/version.json`.

This document states the wire form of seven clientbound packets of the PLAY state:
`set_title_text`, `set_subtitle_text`, `set_titles_animation`, `clear_titles`, `set_player_team`,
`map_item_data` and `boss_event`. It also states what the client keeps from each packet, and what
the client does with a value outside the range of a field.

The document does not prescribe an architecture.

## 0. Conventions

### 0.1 Terms

- **Server**, **client**, **vanilla server**, **vanilla client**, **clientbound**: as `login.md`,
  section 0.1, defines them.
- **Body**: the bytes of a packet after its packet id.
- **Text**: a value of `text-component.md`. Its wire form is the network NBT of TXT-NBT-003.
- **Client tick**: one step of the client game loop. A client runs 20 client ticks in one second.
- **Decode error**: the client cannot read a field, or bytes remain after the last field.
- **Close**: the client ends the connection and shows the disconnect screen.
- **Title**, **subtitle**: the two texts that the client shows in the centre of the screen.
- **Title times**: the three times of a title: the fade-in, the stay and the fade-out.
- **Title show**: the period in which the client shows a title. It is the sum of the title times.
- **Team**: a named group of members with one group of settings.
- **Member name**: the text that identifies one member of a team.
- **Settings**: the fields of DISP-TEAM-002.
- **Map data**: the scale, the lock, the decorations and the pixels that the client keeps for one
  map id.
- **Pixel**: one of the 128 × 128 places of the map. Column 0 is the west side and row 0 is the
  north side.
- **Region**: a rectangle of pixels.
- **Decoration**: an icon on the map, for example the marker of a player or of a banner.
- **Colour byte**: the value of one pixel (DISP-MAP-007).
- **Boss bar**: a bar at the top of the screen, with a name and a progress.

### 0.2 Wire types

`login.md`, section 0.2, defines VarInt, String (n), UUID, Boolean, Byte and Optional X. This
document adds these types. Each number is big-endian.

| Type | Form |
|------|------|
| Text | the network NBT of TXT-NBT-003 |
| Int | 4 signed bytes |
| Float | 4 bytes, IEEE 754 single precision |
| Unsigned Byte | 1 byte, 0 to 255 |
| List of X | a VarInt count, then that number of X |

A VarInt that holds an id is a plain id. No id of this document has an offset of 1.

### 0.3 Provenance and confidence

This document uses the provenance labels of `registry.md`, section 0.3. The kinds of rule are those
of `README.md`, section "Semantics, not accidents".

### 0.4 Artefacts cited

The directory `docs/spec/fixtures/display-packets/` has these files:

- `titles.json`, `team.json`, `boss-bar.json`, `map.json` and `map-full-region.json`: packet bodies
  that a vanilla server sent, with the console command or the action that caused each one;
- `client-reactions.json`: packet bodies that the vanilla client received from an injector, and the
  reaction of the client;
- the `client-*.png` files: screenshots of the vanilla client for the cases of
  `client-reactions.json`.

`assets/mcrs/reports/registries.json` gives the ids of `minecraft:map_decoration_type`.

### 0.5 ID prefixes

| Prefix | Subject |
|--------|---------|
| `DISP-GEN` | rules for all the packets |
| `DISP-TTL` | the four title packets |
| `DISP-TEAM` | `set_player_team` |
| `DISP-MAP` | `map_item_data` |
| `DISP-BAR` | `boss_event` |

### 0.6 Scope

Out of scope:

- the behaviour of the commands `/title`, `/team` and `/bossbar`;
- the way in which a server fills a map and selects its decorations;
- the position, the fonts and the sprites of a title, a map or a boss bar on the screen;
- the text of the action bar;
- the effect of a team on collision, damage and the name tag, after the client knows the settings.

---

## 1. All the packets

### DISP-GEN-001: A body that the client cannot read

- **Observer:** the vanilla client.
- **Inputs:** a body of one of the seven packets with one of these defects:
  - a byte remains after the last field;
  - a count or a length is larger than the number of bytes that remain, or a count is negative;
  - an id has no meaning, for the fields that DISP-MAP-003, DISP-BAR-001, DISP-BAR-003 and
    DISP-BAR-004 name.
- **Behavior:** the client must treat the body as a decode error and close the connection. A server
  must not send such a body.

Provenance: `source_suggested_black_box_confirmed` (`client-reactions.json`, cases `trailing-byte`,
`map-length-high`, `decoration-count-minus-1`, `decoration-type-high`, `bar-operation-6`,
`bar-colour-7` and `bar-style-5`). Kind: wire. Confidence: high.

### DISP-GEN-002: The size of a text

- **Observer:** the vanilla client.
- **Inputs:** a text in one of the seven packets.
- **Behavior:** the depth limit of TXT-NBT-005 applies to each text. The size quota of TXT-NBT-005
  applies only to the name of a decoration (DISP-MAP-003). The other texts have no size quota.

Provenance: `source_suggested_black_box_confirmed` for the size quota (`client-reactions.json`,
cases `large-title` and `large-decoration-name`). Kind: wire. Confidence: high.

---

## 2. Titles

### DISP-TTL-001: `set_title_text` and `set_subtitle_text`

- **Observer:** the vanilla client.
- **Inputs:** the body of the packet.
- **Behavior:** each of the two packets has one field:

| Order | Field | Type | Meaning |
|-------|-------|------|---------|
| 1 | text | Text | the new title or the new subtitle |

- **Postconditions:**
  - `set_title_text` starts a title show with the current title times. A new title replaces the old
    title and starts a new title show.
  - `set_subtitle_text` starts no title show. The client keeps the subtitle and shows it with the
    title, also with a title that comes later.
  - When the title show ends, the client removes the title and the subtitle.
  - The empty text is a valid value.

Provenance: `source_suggested_black_box_confirmed` (`titles.json`; `client-reactions.json`, cases
`subtitle-alone` and `title-after-subtitle`). Kind: wire. Confidence: high.

### DISP-TTL-002: `set_titles_animation`

- **Observer:** the vanilla client.
- **Inputs:** the body of the packet.
- **Behavior:** the packet has three fields:

| Order | Field | Type | Unit | Start value in the client |
|-------|-------|------|------|---------------------------|
| 1 | fade-in | Int | client ticks | 10 |
| 2 | stay | Int | client ticks | 70 |
| 3 | fade-out | Int | client ticks | 20 |

- **Postconditions:**
  - The client keeps the title times for each later title, until a packet changes them.
  - When a title show runs, it starts again with the new title times.

Provenance: `source_suggested_black_box_confirmed` (`titles.json`; `client-reactions.json`, cases
`negative-times`, `clear-true` and `times-in-show-2`). Kind: wire. Confidence: high.

### DISP-TTL-003: A negative time

- **Observer:** the vanilla client.
- **Inputs:** a `set_titles_animation` with one or more negative times.
- **Behavior:** for each negative time, the client must keep its current value of that time. The
  client applies the other times. The connection stays open.

Provenance: `source_suggested_black_box_confirmed` (`client-reactions.json`, case
`negative-times`). Kind: wire. Confidence: high.

### DISP-TTL-004: `clear_titles`

- **Observer:** the vanilla client.
- **Inputs:** the body of the packet.
- **Behavior:** the packet has one field:

| Order | Field | Type | Meaning |
|-------|-------|------|---------|
| 1 | reset times | Boolean | true also resets the title times |

- **Postconditions:**
  - Both values remove the title and the subtitle, and end the title show.
  - `false` keeps the title times. `/title <targets> clear` sends `false`.
  - `true` sets the title times to 10, 70 and 20 client ticks. `/title <targets> reset` sends `true`.

Provenance: `source_suggested_black_box_confirmed` (`titles.json`; `client-reactions.json`, cases
`clear-false`, `clear-true` and `titles-end`). Kind: wire. Confidence: high.

---

## 3. Teams

### DISP-TEAM-001: The layout and the actions

- **Observer:** the vanilla client.
- **Inputs:** the body of `set_player_team`.
- **Behavior:** the packet has these fields, in this order:

| Order | Field | Type | Present |
|-------|-------|------|---------|
| 1 | team name | String (32767) | always |
| 2 | action | Byte | always |
| 3 | settings | DISP-TEAM-002 | for the actions 0 and 2 |
| 4 | members | List of String (32767) | for the actions 0, 3 and 4 |

The actions are:

| Action | Meaning | Fields after the action |
|--------|---------|-------------------------|
| 0 | create the team | settings, then members |
| 1 | remove the team | none |
| 2 | change the settings | settings |
| 3 | add members | members |
| 4 | remove members | members |

- **Postconditions:**
  - The team name is the key of the team. It is not a text, and the client does not show it.
  - An empty list of members is a valid value. The server sends it for a new team.
  - For each other action, the packet has only the fields 1 and 2. The client must ignore such a
    packet and keep the connection open.

Provenance: `source_suggested_black_box_confirmed` (`team.json`; `client-reactions.json`, cases
`team-unknown-action`, `team-negative-action` and `team-trailing-settings`). Kind: wire.
Confidence: high.

### DISP-TEAM-002: The settings

- **Observer:** the vanilla client.
- **Inputs:** the settings of the actions 0 and 2.
- **Behavior:** the settings have these fields, in this order:

| Order | Field | Type | Meaning |
|-------|-------|------|---------|
| 1 | display name | Text | the name that the client shows for the team |
| 2 | prefix | Text | the text before the name of a member |
| 3 | suffix | Text | the text after the name of a member |
| 4 | name tag visibility | VarInt | an id of DISP-TEAM-003 |
| 5 | collision rule | VarInt | an id of DISP-TEAM-003 |
| 6 | colour | Optional VarInt | an id of DISP-TEAM-004 |
| 7 | options | Byte | a bit set of DISP-TEAM-005 |

- **Postconditions:**
  - A packet with settings always has the 7 fields. The client replaces all the settings.
  - An absent colour means that the team has no colour.

Provenance: `source_suggested_black_box_confirmed` (`team.json`). Kind: wire. Confidence: high.

### DISP-TEAM-003: Name tag visibility and collision rule

- **Observer:** the vanilla client.
- **Inputs:** the fields 4 and 5 of the settings.
- **Behavior:** each field has its own ids:

| Id | Name tag visibility | Collision rule |
|----|---------------------|----------------|
| 0 | `always` | `always` |
| 1 | `never` | `never` |
| 2 | `hideForOtherTeams` | `pushOtherTeams` |
| 3 | `hideForOwnTeam` | `pushOwnTeam` |

- **Postconditions:** the client must use the id 0 for each other id, also for a negative id. The
  connection stays open.

Provenance: `source_suggested_black_box_confirmed` (`team.json`; `client-reactions.json`, cases
`team-never`, `team-unknown-ids` and `team-negative-ids`). Kind: wire. Confidence: high.

### DISP-TEAM-004: The colour

- **Observer:** the vanilla client.
- **Inputs:** the field 6 of the settings, when it is present.
- **Behavior:** the ids are:

| Id | Colour | Id | Colour |
|----|--------|----|--------|
| 0 | `black` | 8 | `dark_gray` |
| 1 | `dark_blue` | 9 | `blue` |
| 2 | `dark_green` | 10 | `green` |
| 3 | `dark_aqua` | 11 | `aqua` |
| 4 | `dark_red` | 12 | `red` |
| 5 | `dark_purple` | 13 | `light_purple` |
| 6 | `gold` | 14 | `yellow` |
| 7 | `gray` | 15 | `white` |

- **Postconditions:** the client must use the id 0 (`black`) for each other id, also for a negative
  id. The connection stays open.

Provenance: `source_suggested_black_box_confirmed` (`team.json`; `client-reactions.json`, cases
`team-unknown-ids` and `team-negative-ids`). Kind: wire. Confidence: high.

### DISP-TEAM-005: The options

- **Observer:** the vanilla client.
- **Inputs:** the field 7 of the settings.
- **Behavior:** the bits are:

| Bit | Meaning when the bit is set |
|-----|-----------------------------|
| `0x01` | members can damage each other (friendly fire) |
| `0x02` | members see the invisible members of the team |

- **Postconditions:** a new team has the value 3. A server must write 0 in each other bit. The client
  must ignore each other bit.

Provenance: `source_suggested_black_box_confirmed` (`team.json`; `client-reactions.json`, case
`team-unknown-ids`). Kind: wire. Confidence: high.

### DISP-TEAM-006: The member name

- **Observer:** the vanilla client.
- **Inputs:** an entry of the list of members.
- **Behavior:** the member name of a player is the name of the player profile. The member name of
  each other entity is its UUID in lower-case hexadecimal digits with hyphens, for example
  `00000001-0000-0002-0000-000300000004`. A list can hold the two forms together.
- **Postconditions:** a member name can also name a player that is not online. The client keeps such
  a name.

Provenance: `source_suggested_black_box_confirmed` (`team.json`). Kind: wire. Confidence: high.

### DISP-TEAM-007: The result of each action

- **Observer:** a player who sees the name tag of a member.
- **Inputs:** a `set_player_team` with an action of 0 to 4; the teams of the client.
- **Behavior:**
  - The action 0 with a team name that the client does not know makes the team.
  - The action 0 with a team name that the client knows applies the settings and adds the members.
    The team keeps the members that it has.
  - The actions 1 to 4 with a team name that the client does not know have no result.
  - A member is in at most one team. A name that joins a team leaves its old team.
  - The action 1 removes the team. Its members are then in no team.
- **Postconditions:** in each of these cases the connection stays open.

Provenance: `source_suggested_black_box_confirmed` (`client-reactions.json`, cases
`team-create-again`, `team-unknown-team`, `team-move` and `team-remove`). Kind: semantic.
Confidence: high.

### DISP-TEAM-008: The removal of a name that is not a member

- **Observer:** a user of the library whose server sends the packet; the vanilla client.
- **Inputs:** the action 4 for a team that the client knows, with a name that is not in that team.
- **Behavior:** a server must not send such a name, because the vanilla client closes the
  connection. The client of this specification must ignore the name, apply the other names and keep
  the connection open.

Provenance: `design` for the client, because one name without a member does no damage. The reaction
of the vanilla client is `source_suggested_black_box_confirmed` (`client-reactions.json`, case
`team-remove-stranger`). Kind: deviation (section 6). Confidence: high.

---

## 4. Maps

### DISP-MAP-001: The layout of `map_item_data`

- **Observer:** the vanilla client.
- **Inputs:** the body of the packet.
- **Behavior:** the packet has these fields, in this order:

| Order | Field | Type | Meaning |
|-------|-------|------|---------|
| 1 | map id | VarInt | the value of the item component `minecraft:map_id` |
| 2 | scale | Byte | 0 to 4. One pixel covers `2^scale` × `2^scale` blocks |
| 3 | locked | Boolean | true when the map does not change |
| 4 | decorations | Optional List of DISP-MAP-003 | the decorations of the map |
| 5 | region | DISP-MAP-004 | the pixels that change |

- **Postconditions:** the fields 4 and 5 are independent. A packet can have one of them, the two of
  them or none of them.

Provenance: `source_suggested_black_box_confirmed` (`map.json`, `map-full-region.json`). Kind: wire.
Confidence: high.

### DISP-MAP-002: The presence of the decorations

- **Observer:** a player who looks at the map.
- **Inputs:** the field 4 of the packet.
- **Behavior:**
  - When the list is absent (one byte `0x00`), the client must keep its decorations.
  - When the list is present, it replaces all the decorations of the map.
  - When the list is present and empty (`0x01 0x00`), the client must remove all the decorations.
- **Postconditions:** the packet has no form that changes one decoration.

Provenance: `source_suggested_black_box_confirmed` (`map.json`; `client-reactions.json`, cases
`map-partial`, `map-absent-list` and `map-empty-list`). Kind: wire. Confidence: high.

### DISP-MAP-003: The entry of a decoration

- **Observer:** the vanilla client.
- **Inputs:** an entry of the list of the field 4.
- **Behavior:** an entry has these fields, in this order:

| Order | Field | Type | Meaning |
|-------|-------|------|---------|
| 1 | type | VarInt | the id in the registry `minecraft:map_decoration_type` |
| 2 | x | Byte | the position from west to east |
| 3 | y | Byte | the position from north to south |
| 4 | rotation | Byte | 0 to 15, in steps of 1/16 turn |
| 5 | name | Optional Text | the text below the icon |

- **Postconditions:**
  - The type has no offset: the id 0 is `minecraft:player`. An id that is not in the registry is a
    decode error.
  - The unit of `x` and `y` is a half pixel, and 0 is the centre of the map. The range is −128 to
    127, from one edge of the map to the opposite edge.
  - A decoration with the offset `d` from the centre, in pixels, has the position `trunc(2d + 0.5)`.
    `trunc` removes the fraction. The position is −128 for `d ≤ −63` and 127 for `d ≥ 63`.
  - The rotation 0 points to the south, 4 to the west, 8 to the north and 12 to the east. These are
    the directions of the marker of a player. The rotation grows clockwise.
  - The client must use only the low 4 bits of the rotation. A server must write 0 in the high bits.
  - An absent name is one byte `0x00`.

Provenance: `source_suggested_black_box_confirmed` (`map.json`; `client-reactions.json`, cases
`map-rotation-bits` and `decoration-type-high`). Kind: wire. Confidence: high.

### DISP-MAP-004: The region

- **Observer:** the vanilla client.
- **Inputs:** the field 5 of the packet.
- **Behavior:** the region has these fields, in this order:

| Order | Field | Type | Range | Present |
|-------|-------|------|-------|---------|
| 1 | width | Unsigned Byte | 0 to 128 | always |
| 2 | height | Unsigned Byte | 1 to 128 | when the width is not 0 |
| 3 | start column | Unsigned Byte | 0 to 127 | when the width is not 0 |
| 4 | start row | Unsigned Byte | 0 to 127 | when the width is not 0 |
| 5 | length | VarInt | width × height | when the width is not 0 |
| 6 | colours | `length` bytes | DISP-MAP-007 | when the width is not 0 |

- **Postconditions:**
  - An absent region is one byte `0x00`, the width 0. No byte follows it.
  - The width 128 is the byte `0x80`. The client reads the four bytes as unsigned values.
  - The length is a separate field, although width × height gives the same number.
  - The region stays in the map: `start column + width ≤ 128` and `start row + height ≤ 128`.
  - A full map has the header `80 80 00 00 80 80 01`, then 16384 colour bytes.

Provenance: `source_suggested_black_box_confirmed` (`map.json`, `map-full-region.json`). Kind: wire.
Confidence: high.

### DISP-MAP-005: The order of the colour bytes

- **Observer:** a player who looks at the map.
- **Inputs:** a region with the width `w`.
- **Behavior:** the colour bytes go row by row, from the north to the south. In a row, they go from
  the west to the east. The byte with the index `i` has the column
  `start column + (i mod w)` and the row `start row + floor(i / w)`.
- **Postconditions:** the client must keep each pixel outside the region.

Provenance: `source_suggested_black_box_confirmed` (`map.json`, case `region-2-by-3`;
`client-reactions.json`, cases `map-full` and `map-partial`). Kind: wire. Confidence: high.

### DISP-MAP-006: A region with wrong values

- **Observer:** a user of the library whose server sends the packet; the vanilla client.
- **Inputs:** a region with a width that is not 0 and with one of the values of the table.
- **Behavior:** a server must not send such a region. The client must do this:

| Region | Result in the client |
|--------|----------------------|
| `length` < width × height | close |
| `start row + height` > 128 | close |
| `start column + width` > 128 | close |
| `length` > width × height, and the region is in the map | use the first width × height bytes and ignore the others |
| height 0 | change no pixel |

Provenance: `source_suggested_black_box_confirmed` for each row except the third
(`client-reactions.json`, cases `map-short-data`, `map-empty-data`, `map-index-high`,
`map-long-data` and `map-height-0`). `design` for the third row, because a region that leaves the
map is an error on each side. Kind: wire, and deviation for the third row (section 6).
Confidence: high.

### DISP-MAP-007: The colour byte

- **Observer:** a player who looks at the map.
- **Inputs:** a colour byte `b`, as an unsigned value.
- **Behavior:** the base colour is `floor(b / 4)` and the shade is `b mod 4`. Each channel of the
  colour is `floor(c × m / 255)`. The value `c` is the channel of the base colour, and `m` comes from
  the shade:

| Shade | `m` |
|-------|-----|
| 0 | 180 |
| 1 | 220 |
| 2 | 255 |
| 3 | 135 |

The base colours are:

| Id | RGB | Id | RGB | Id | RGB | Id | RGB |
|----|-----|----|-----|----|-----|----|-----|
| 0 | transparent | 16 | `B24CD8` | 32 | `4A80FF` | 48 | `4C3223` |
| 1 | `7FB238` | 17 | `6699D8` | 33 | `00D93A` | 49 | `4C522A` |
| 2 | `F7E9A3` | 18 | `E5E533` | 34 | `815631` | 50 | `8E3C2E` |
| 3 | `C7C7C7` | 19 | `7FCC19` | 35 | `700200` | 51 | `251610` |
| 4 | `FF0000` | 20 | `F27FA5` | 36 | `D1B1A1` | 52 | `BD3031` |
| 5 | `A0A0FF` | 21 | `4C4C4C` | 37 | `9F5224` | 53 | `943F61` |
| 6 | `A7A7A7` | 22 | `999999` | 38 | `95576C` | 54 | `5C191D` |
| 7 | `007C00` | 23 | `4C7F99` | 39 | `706C8A` | 55 | `167E86` |
| 8 | `FFFFFF` | 24 | `7F3FB2` | 40 | `BA8524` | 56 | `3A8E8C` |
| 9 | `A4A8B8` | 25 | `334CB2` | 41 | `677535` | 57 | `562C3E` |
| 10 | `976D4D` | 26 | `664C33` | 42 | `A04D4E` | 58 | `14B485` |
| 11 | `707070` | 27 | `667F33` | 43 | `392923` | 59 | `646464` |
| 12 | `4040FF` | 28 | `993333` | 44 | `876B62` | 60 | `D8AF93` |
| 13 | `8F7748` | 29 | `191919` | 45 | `575C5C` | 61 | `7FA796` |
| 14 | `FFFCF5` | 30 | `FAEE4D` | 46 | `7A4958` | 62 | none |
| 15 | `D87F33` | 31 | `5CDBD5` | 47 | `4C3E5C` | 63 | none |

- **Postconditions:** the base colour 0 is transparent for each shade. The base colours 62 and 63 have
  no colour, and the client shows them as transparent. A server must not send them.

Provenance: `source_suggested_black_box_confirmed` (`client-reactions.json`, cases `map-full` and
`map-transparent`). Kind: client agreement. Confidence: high.

### DISP-MAP-008: The scale and the lock of a known map

- **Observer:** a player who reads the tooltip of a filled map.
- **Inputs:** a `map_item_data` for a map id that the client knows, with a different scale or a
  different lock.
- **Behavior:** a server must not send such a packet. A map with a new scale or a new lock gets a new
  map id. The client can use the old values or the new values.
- **Postconditions:** the client uses the decorations and the region of the packet, and the
  connection stays open.

Provenance: `design`, because the vanilla server never changes these fields for a map id
(`map-full-region.json`, cases `scale-1` and `locked`). Kind: unspecified. Confidence: high.

---

## 5. Boss bars

### DISP-BAR-001: The layout and the operations

- **Observer:** the vanilla client.
- **Inputs:** the body of `boss_event`.
- **Behavior:** the packet starts with these fields:

| Order | Field | Type | Meaning |
|-------|-------|------|---------|
| 1 | bar id | UUID | the key of the boss bar |
| 2 | operation | VarInt | 0 to 5 |

The operation selects the fields that follow, in this order:

| Operation | Meaning | Fields |
|-----------|---------|--------|
| 0 | add | name (Text), progress (Float), colour (VarInt), style (VarInt), flags (Unsigned Byte) |
| 1 | remove | none |
| 2 | update the progress | progress (Float) |
| 3 | update the name | name (Text) |
| 4 | update the style | colour (VarInt), style (VarInt) |
| 5 | update the flags | flags (Unsigned Byte) |

- **Postconditions:** each other operation is a decode error.

Provenance: `source_suggested_black_box_confirmed` (`boss-bar.json` for the operations 0 to 4;
`client-reactions.json`, cases `bar-flags` and `bar-operation-6`). Kind: wire. Confidence: high.

### DISP-BAR-002: The progress

- **Observer:** a player who looks at the boss bar.
- **Inputs:** the progress of the operations 0 and 2.
- **Behavior:** the progress is the part of the bar that is full, from 0.0 (empty) to 1.0 (full). A
  server must send a value in this range.
- **Postconditions:**
  - The client must show a value above 1.0 as a full bar.
  - The client must show a value below 0.0 and NaN as an empty bar.
  - The connection stays open for each value.

Provenance: `source_suggested_black_box_confirmed` for the range, the empty bar and the open
connection (`boss-bar.json`; `client-reactions.json`, cases `bar-progress-2`,
`bar-progress-minus-1` and `bar-progress-nan`). `design` for a value above 1.0, because the bar has a
fixed width. Kind: wire, and deviation for a value above 1.0 (section 6). Confidence: high.

### DISP-BAR-003: The colour

- **Observer:** the vanilla client.
- **Inputs:** the colour of the operations 0 and 4.
- **Behavior:** the ids are 0 `pink`, 1 `blue`, 2 `red`, 3 `green`, 4 `yellow`, 5 `purple` and
  6 `white`. Each other id is a decode error.

Provenance: `source_suggested_black_box_confirmed` (`boss-bar.json`; `client-reactions.json`, case
`bar-colour-7`). Kind: wire. Confidence: high.

### DISP-BAR-004: The style

- **Observer:** the vanilla client.
- **Inputs:** the style of the operations 0 and 4.
- **Behavior:** the ids are 0 `progress` (no notches), 1 `notched_6`, 2 `notched_10`, 3 `notched_12`
  and 4 `notched_20`. Each other id is a decode error.

Provenance: `source_suggested_black_box_confirmed` (`boss-bar.json`; `client-reactions.json`, case
`bar-style-5`). Kind: wire. Confidence: high.

### DISP-BAR-005: The flags

- **Observer:** the vanilla client.
- **Inputs:** the flags of the operations 0 and 5.
- **Behavior:** the bits are:

| Bit | Meaning when the bit is set | Boss bar with the bit |
|-----|-----------------------------|-----------------------|
| `0x01` | the client makes the sky and the world darker | the wither |
| `0x02` | the client plays the boss music in the End | the ender dragon |
| `0x04` | the client shows dense fog | the ender dragon |

- **Postconditions:**
  - A server must write 0 in each other bit. The client must ignore each other bit.
  - The flags of the operation 5 replace all the flags of the boss bar.

Provenance: `source_suggested_black_box_confirmed` (`boss-bar.json`; `client-reactions.json`, cases
`bar-flags` and `bar-flags-high-bits`). Kind: wire. Confidence: high.

### DISP-BAR-006: An operation for a known or an unknown bar id

- **Observer:** a user of the library whose server sends the packet; the vanilla client.
- **Inputs:** a bar id and an operation of 0 to 5.
- **Behavior:**
  - The operation 0 for a bar id that the client knows replaces that boss bar.
  - The operation 1 for a bar id that the client does not know has no result.
  - A server must not send the operations 2 to 5 for a bar id that the client does not know. The
    vanilla client closes the connection for such an operation. The client of this specification
    must ignore the operation and keep the connection open.

Provenance: `source_suggested_black_box_confirmed` for the first two items and for the reaction of
the vanilla client (`client-reactions.json`, cases `bar-add-again`, `bar-unknown-remove`,
`bar-unknown-progress`, `bar-unknown-name`, `bar-unknown-style` and `bar-unknown-flags`). `design`
for the client in the third item, because the packet asks for no visible result. Kind: semantic, and
deviation for the third item (section 6). Confidence: high.

---

## 6. Intentional deviations

### The removal of a name that is not a member

- **Rule:** DISP-TEAM-008.
- **Reference:** the vanilla client closes the connection.
- **Reason:** the packet asks for a result that is already true. A close is an accident of the error
  path, and it ends the session of the player.
- **Visible to the client:** no from a server that obeys the rule. A player of a server that sends
  such a packet stays in the game.
- **Bug reference:** none.
- **Test:** a differential test accepts the difference for this input.

### A region that leaves the map at the east side

- **Rule:** DISP-MAP-006.
- **Reference:** the vanilla client writes the pixels past column 127 into the next rows, from
  column 0. It closes the connection only when a pixel is past the last pixel of the map.
- **Reason:** the result is a wrong picture. Such a region is an error of the server.
- **Visible to the client:** yes. The player gets the disconnect screen in place of a wrong picture.
- **Bug reference:** none.
- **Test:** a differential test accepts the difference for this input.

### A progress above 1.0

- **Rule:** DISP-BAR-002.
- **Reference:** the vanilla client draws the bar past its right end, with pixels that are not of the
  bar.
- **Reason:** the result is a wrong picture. No player can read a progress from it.
- **Visible to the client:** yes. The player sees a full bar in place of a wrong picture.
- **Bug reference:** none.
- **Test:** a differential test accepts the difference for this input.

### An update of an unknown boss bar

- **Rule:** DISP-BAR-006.
- **Reference:** the vanilla client closes the connection for each of the operations 2 to 5.
- **Reason:** the client has nothing to update. A close is an accident of the error path, and the
  operation 1 has no result for the same bar id.
- **Visible to the client:** no from a server that obeys the rule. A player of a server that sends
  such a packet stays in the game.
- **Bug reference:** none.
- **Test:** a differential test accepts the difference for this input.

---

## 7. Experiments

The files are in `tools/vanilla-server/experiments/display-packets`. Its `README.md` gives the
command lines.

### DISP-EXP-001: The bodies of the server

1. Run `commands.txt` with `actions.txt` against the vanilla server.
2. Read the bodies of the seven packets from the two session files.

Result: `titles.json`, `team.json`, `boss-bar.json`, `map.json` and `map-full-region.json`. They
confirm the layouts and the ids of sections 2 to 5. The vanilla server sends no boss bar
operation 5, so no server body exists for it.

### DISP-EXP-002: The reactions of the client in one session

1. Start the vanilla server with `client-commands.txt`.
2. Connect the vanilla client through the injector with `client-frames.txt` and `client-input.txt`.
3. Take a screenshot after each marker.

Result: `client-reactions.json` and the screenshots. The connection stays open for each marker of
`client-input.txt`.

### DISP-EXP-003: The bodies that close the connection

1. Connect the vanilla client through the injector one time for each other marker of
   `client-frames.txt`, and one time for each large frame.
2. Read the time of the close from the log of the injector.

Result: `client-reactions.json`. The client closes the connection for each of these markers except
`large-title`.

---

## 8. Unresolved

None.
