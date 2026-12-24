# The player list on the screen: behavioural specification

Version: see `assets/minecraft/version.json`.

This document states how the client draws the player list while the player holds its key. It states the
order of the rows, the columns, the sizes, the parts of a row, the header and the footer. It also states
what an entry with no player does to the rest of the client. From this document, a designer can
calculate the picture that a set of entries gives.

`player-list.md` states which entries the server sends for its players, and when.

The document does not prescribe an architecture.

## 0. Conventions

### 0.1 Terms

- **Entry**: what the client keeps for one UUID of `player_info_update`.
- **Listed entry**: an entry whose field "listed" is true.
- **Made entry**: an entry whose UUID is not the UUID of a player. A server uses such an entry for a
  heading, for a blank row or for a second row of a player.
- **Overlay**: the picture of the player list.
- **Drawn entry**: a listed entry that has a row in the overlay (CPL-FILL-001).
- **Row**: the place of one drawn entry. **Cell**: the rectangle of a row.
- **Profile name**: the name of the action "add player".
- **Display name**: the text of the action "display name". An entry can have no display name.
- **Row name**: the text that a row shows (CPL-ROW-002).
- **Spectator entry**: an entry with the game mode spectator (id 3).
- **List order**: the signed 32-bit value of the action "list order".
- **List objective**: the scoreboard objective in the display slot 0, which is the slot of the player
  list.
- **Team key**: the team name of `display-packets.md`, DISP-TEAM-001, of the team that has the profile
  name as a member. With no team, it is the empty string.
- **GUI unit**, **W**: as `client-chat.md`, section 0.1, defines them.
- **Local world**: as `client-menu.md`, section 0.1, defines it.
- **HUD**: as `client-hotbar.md`, section 0.1, defines it.
- **Hidden HUD**: as `client-health-hud.md`, section 0.1, defines it.
- **Level loading screen**: as `client-title-screen.md`, section 0.1, defines it.
- **GUI sprite**: as `client-gui-sprite.md`, section 0.1, defines it.
- **Text width** `w`: the width of a text (FONT-WID-001). A text on one line keeps each line break as a
  glyph with the width 9.

`floor` rounds down and `ceil` rounds up.

### 0.2 Provenance, kind and observer

The labels of `registry.md`, section 0.3, apply. The kinds of rule are those of `README.md`,
section "Semantics, not accidents". The provenance line of a rule names the experiment of section 10
that confirms it.

The observer of each rule is a player who holds the key of the player list at a known GUI scale. A
parity test compares image values with a tolerance of `3/255`. An example is the picture of a
`player_info_update` that a server writes.

### 0.3 Artefacts cited

- `assets/minecraft/textures/gui/sprites/icon/ping_unknown.png` and `ping_1.png` to `ping_5.png` of the
  client jar. Each image has 10 × 8 pixels.
- `assets/minecraft/textures/gui/sprites/hud/heart/` of the client jar: 9 × 9 pixels for each image.
- `assets/minecraft/textures/entity/player/` of the client jar: the default skins.
- The directory `docs/spec/fixtures/client-player-list/`. Each image is a part of an image of the
  vanilla client with the GUI scale 2, 3 or 4. One pixel of the image is one GUI unit.
  - `measurements.json`: the values of the experiments of section 10;
  - `order.png`: the scenes `order-list`, `order-team` and `order-name`;
  - `equal.png`: the scenes `order-equal`, `order-equal-more` and `order-equal-fewer` of two sessions;
  - `columns.png`: 1, 20, 21, 41, 61 and 85 listed entries;
  - `rows.png`: the scenes `ping`, `look`, `score`, `hearts` and `hat`, and the option Text Background;
  - `widths.png`: the scenes `empty-21`, `long-1` and `long-4`;
  - `header.png`: the scenes `tab-lines`, `tab-break`, `tab-wrap`, `tab-long-word` and `tab-zero`;
  - `sections.png`: three sections of 20 rows;
  - `side.png`: the command suggestions, the social interactions screen, the spectator menu and a player
    entity with made entries;
  - `states.png`: the scene `look` with the online mode false, the overlay after the configuration, and the
    local world of CPL-EXP-004.

### 0.4 ID prefixes

| Prefix | Subject |
|--------|---------|
| `CPL-ENT` | the entry, its default values and its names |
| `CPL-ORD` | the order of the rows |
| `CPL-FILL` | the number of rows and columns |
| `CPL-SHOW` | when the client draws the overlay |
| `CPL-POS` | the sizes and the positions |
| `CPL-ROW` | the head, the row name, the latency icon and the skin |
| `CPL-SCORE` | the list objective |
| `CPL-HF` | the header and the footer |
| `CPL-UPD` | the result of an update |
| `CPL-SIDE` | the results of a made entry in the rest of the client |

### 0.5 Scope

Out of scope:

- the entries that the server sends for its players (`player-list.md`);
- the bytes of the packets of the scoreboard;
- the name plate and the skin of a player in the world, except CPL-SIDE-004;
- the actions of the social interactions screen and of the spectator menu;
- the narration of the overlay.

### 0.6 Constants

| Value | Data | Rule |
|-------|------|------|
| Largest number of drawn entries | 80 | CPL-FILL-001 |
| Largest number of rows in a column | 20 | CPL-FILL-002 |
| Cell | 8 GUI units high; one cell each 9 GUI units | CPL-POS-002 |
| Space between two columns | 5 GUI units | CPL-POS-002 |
| Width limit of all the columns, of the header and of the footer | `W − 50` | CPL-POS-001, CPL-HF-001 |
| Top edge of the first line or cell | 10 | CPL-POS-002 |
| Head | 8 × 8 GUI units; the row name starts at 9 | CPL-ROW-001 |
| Latency icon | 10 × 8 GUI units, 11 GUI units before the right edge of the cell | CPL-ROW-003 |
| Background | `80000000` | CPL-POS-002 |
| Cell colour | `20FFFFFF` | CPL-POS-002 |

---

## 1. The entry

### CPL-ENT-001: The values of an entry

- **Inputs:** the actions of `player_info_update` (PLIST-ENT-001).
- **Behavior:**
  1. The action "add player" for a UUID with no entry makes an entry. Each value that the packet does
     not carry has a default:

| Value | Default |
|-------|---------|
| game mode | survival |
| listed | false |
| latency | 0 |
| display name | none |
| list order | 0 |
| hat | true |

  2. The action "add player" for a UUID with an entry does not change the profile name and the
     properties. The other actions of the packet apply to the entry.
  3. The client ignores the actions for a UUID with no entry when the packet has no action "add player"
     (PLIST-JOIN-004).
  4. `player_info_remove` removes the entry. An "add player" after it makes a new entry.
- **Postconditions:** to change the profile name or the skin of a row, a server must remove the entry
  and add it again.
- **Edge cases:** a game mode id above 3 gives survival.

Provenance: `source_suggested_black_box_confirmed` (CPL-EXP-001, scenes `defaults`, `look` and
`update-add-again`). Kind: client agreement. Confidence: high.

### CPL-ENT-002: The profile name of a made entry

- **Inputs:** the profile name.
- **Behavior:**
  1. A profile name has 0 to 16 UTF-16 code units. With a longer name, the client cannot read the
     packet and closes the connection.
  2. The client does not check the characters. A made entry can have an empty name, a space or a character
     that no player name has.
  3. Several entries can have the same profile name with different UUIDs. Each one has its row. They
     have the same team and the same score (CPL-ORD-001, CPL-SCORE-001).
- **Postconditions:** an entry with an empty profile name and no display name has an empty row name.

Provenance: `source_suggested_black_box_confirmed` (CPL-EXP-001, scenes `order-name`, `order-equal`,
`score`, `name-16` and `name-17`). Kind: client agreement. Confidence: high.

---

## 2. The order and the columns

### CPL-ORD-001: The order of the rows

- **Inputs:** the listed entries.
- **Behavior:** the client sorts the listed entries with these keys. A later key applies only when all
  the earlier keys are equal:
  1. the list order: the larger value is higher;
  2. the game mode: a spectator entry is after each other entry;
  3. the team key: ascending;
  4. the profile name, with no difference between upper case and lower case: ascending.
- **Postconditions:**
  - The comparison of the team key is by UTF-16 code unit, and upper case is different from lower case.
    Thus the team `B` is before the team `a`. An entry with no team is before each entry with a team.
  - The comparison of the profile name is by UTF-16 code unit after a change to lower case. A name that
    is the start of another name is before it. The empty name is the first one.
  - The display name, the latency and the hat do not change the order. The own entry has no special place.
  - The other three game modes are equal for key 2.
- **Edge cases:**
  - `10` is before `9`, `9` is before `_x`, and `_x` is before `a`.
  - The vanilla client draws the list order −2147483648 as the highest row (section 9). A server must
    not send this value. The other values from −2147483647 to 2147483647 have the order of key 1.

Provenance: `source_suggested_black_box_confirmed` (CPL-EXP-001, scenes `order-list`, `order-team` and
`order-name`; `order.png`). Kind: client agreement, and deviation for the list order −2147483648
(section 9). Confidence: high.

### CPL-ORD-002: Entries that are equal in all keys

- **Inputs:** two or more listed entries that are equal in the four keys of CPL-ORD-001.
- **Behavior:** the order of these entries is unspecified. They are adjacent.
- **Postconditions:**
  - The order in the packet and the order of the UUIDs do not decide.
  - The order is different in two sessions with the same packets.
  - The order can change when the server adds or removes another entry. It stays while no entry comes or
    goes.
- **Edge cases:** a server that needs a fixed order must send a different list order or a different
  profile name for each entry. This applies to blank rows only when they differ in a visible part, for
  example the head.

Provenance: `source_suggested_black_box_confirmed` (CPL-EXP-001, scenes `order-equal`,
`order-equal-more` and `order-equal-fewer` in two sessions; `equal.png`). Kind: unspecified.
Confidence: high.

### CPL-FILL-001: The largest number of rows

- **Inputs:** the listed entries in the order of CPL-ORD-001.
- **Behavior:** the client draws the first 80 entries. It draws no other entry.
- **Postconditions:**
  - The overlay shows no sign for the other entries.
  - An entry that is not drawn does not change the number of columns or the width of a column.
  - Blank rows and headings count. A server that fills columns with blank rows must keep the sum at 80
    or below.

Provenance: `source_suggested_black_box_confirmed` (CPL-EXP-001, scenes `count-85` and `wide-81`;
`columns.png`). Kind: layout. Confidence: high.

### CPL-FILL-002: The number of columns and the fill

- **Inputs:** the number `n` of drawn entries.
- **Behavior:**
  1. The number of columns `c` is the smallest number, from 1, with `ceil(n / c) ≤ 20`.
  2. The number of rows of a column is `r = ceil(n / c)`.
  3. The entry with the index `i`, from 0, is in the column `floor(i / r)` and in the row `i mod r` of
     this column. Column 0 is at the left, and row 0 is at the top.
- **Postconditions:** the fill goes down a column, then to the next column. Only the last column can be
  shorter than `r`.

| `n` | Columns | Rows of a column |
|-----|---------|------------------|
| 0 | 1 | 0 |
| 1 to 20 | 1 | `n` |
| 21 to 40 | 2 | `ceil(n / 2)`: 11 to 20 |
| 41 to 60 | 3 | `ceil(n / 3)`: 14 to 20 |
| 61 to 80 | 4 | `ceil(n / 4)`: 16 to 20 |

- **Edge cases:** 21 entries give 11 and 10 rows, not 20 and 1. The length of each column is:

| `n` | Rows of the columns, from the left |
|-----|------------------------------------|
| 20 | 20 |
| 21 | 11, 10 |
| 39 | 20, 19 |
| 40 | 20, 20 |
| 41 | 14, 14, 13 |
| 43 | 15, 15, 13 |
| 60 | 20, 20, 20 |
| 61 | 16, 16, 16, 13 |
| 77 | 20, 20, 20, 17 |
| 80 | 20, 20, 20, 20 |

Provenance: `source_suggested_black_box_confirmed` (CPL-EXP-001, scenes `count-0` to `count-85`;
`columns.png`). The scenes hold the values 0, 1, 20, 21, 40, 41, 60, 61, 80 and 85 of `n`. Kind: layout.
Confidence: high.

### CPL-FILL-003: A column for each section

- **Inputs:** `k` sections, from 1 to 4. Each section is a heading, players and blank rows.
- **Behavior:** each section fills its own column when these conditions are true:
  1. with `k` = 1, the section has at most 20 rows;
  2. with `k` ≥ 2, each section except the last one has exactly `r` rows, and `r` is at most 20;
  3. with `k` ≥ 2, the last section has `r − k + 1` to `r` rows;
  4. the sum `n` of the rows is above `20 · (k − 1)`.
- **Postconditions:**
  - With `r` rows in each section, each heading is at the top of a column. The table gives the smallest
    `r`, and the sizes of the last section that are permitted with `r` = 20.
  - The last section needs blank rows too. With 20 rows, 20 rows and 1 row, `n` is 41. The columns then
    have 14, 14 and 13 rows, and the headings are not at the top.
  - The list order gives the place of a section. Each entry of a section has a larger list order than
    each entry of the next section. In a section, the heading has the largest value, and the blank rows
    have the smallest values.
  - Players of a section can have the same list order. The game mode, the team key and the profile name
    then give their order. A player who becomes a spectator goes below the other players of this list
    order.

| `k` | Smallest `r` | Rows of the last section with `r` = 20 |
|-----|--------------|----------------------------------------|
| 2 | 11 | 19 or 20 |
| 3 | 14 | 18 to 20 |
| 4 | 16 | 17 to 20 |

- **Edge cases:** a listed entry that the server did not count moves each later row by one place. An
  example is the entry of a new player. The number of columns can also change.

Provenance: `source_suggested_black_box_confirmed` (CPL-EXP-001, scene `sections`; `sections.png`), and
the calculation of CPL-FILL-002 for `r` below 20. Kind: layout. Confidence: high.

---

## 3. When the overlay shows

### CPL-SHOW-001: The conditions of the overlay

- **Inputs:** the key binding `key.playerlist`; the listed entries; the list objective.
- **Behavior:** the client draws the overlay in each frame in which the key binding is down. The default
  key is Tab. The client does not draw it in these cases:
  1. The world is a local world of this client, there is at most one listed entry, and there is no list
     objective.
  2. The HUD is hidden.
  3. The level loading screen shows.
- **Postconditions:**
  - On a server, the overlay shows also with one listed entry and with none. It is the same when the one
    listed entry is the own entry of the player.
  - In case 1, a header or a footer does not make the overlay show.
  - The own entry has no special place. A server can set it to not listed, and the overlay then has no
    row for the player.
- **Edge cases:** with no listed entry, the overlay on a server is a dark line (CPL-POS-002). The line is
  24 GUI units wide and 1 GUI unit high. A header is above it, and a footer is below it.

Provenance: `source_suggested_black_box_confirmed` (CPL-EXP-001, scenes `count-0` and `count-1`;
CPL-EXP-003 for the hidden HUD; CPL-EXP-004 for the local world; the experiment of `client-hotbar.md`,
CHB-HUD-003, for the level loading screen). Kind: semantic. Confidence: high.

### CPL-SHOW-002: A screen closes the overlay

- **Inputs:** a screen that opens while the key is down.
- **Behavior:** the client releases each key binding when a screen opens. The overlay thus goes away. A
  press of the key in an open screen does not show the overlay.
- **Postconditions:** the overlay and the chat screen do not show together.

Provenance: `source_suggested_black_box_confirmed` (CPL-EXP-003). Kind: semantic. Confidence: high.

---

## 4. Sizes and positions

### CPL-POS-001: The width of a column

- **Inputs:** `W`; the drawn entries; the number of columns `c`.
- **Behavior:**
  1. The space for the head, `hw`, is 9 when the client draws heads (CPL-ROW-001), and 0 in the other case.
  2. The space for the name, `nw`, is the largest text width of the row names of all drawn entries.
  3. The space for the score, `sw`, is the value of CPL-SCORE-001 or CPL-SCORE-002. With no list objective
     it is 0.
  4. The column width is `cw = floor(min(c · (hw + nw + sw + 13), W − 50) / c)`.
- **Postconditions:**
  - All the columns have the same width. The widest row name of the full list sets it, also when it is a
    heading.
  - With only empty row names and no list objective, `cw` is 22 with heads and 13 without heads.
  - A row name that is not empty makes each column wider until the limit `W − 50`. The spaces between
    the columns do not count for the limit.
- **Edge cases:** all row names fit when `nw ≤ floor((W − 50) / c) − hw − sw − 13`. With heads and no list
  objective, the largest `nw` that fits is:

| `W` | 1 column | 2 columns | 3 columns | 4 columns |
|-----|----------|-----------|-----------|-----------|
| 320 | 248 | 113 | 68 | 45 |
| 427 | 355 | 166 | 103 | 72 |
| 480 | 408 | 193 | 121 | 85 |
| 640 | 568 | 273 | 174 | 125 |
| 960 | 888 | 433 | 281 | 205 |

Provenance: `source_suggested_black_box_confirmed` (CPL-EXP-001 with `W` = 480, 640 and 960; each pixel
of the scenes `sections`, `long-1`, `long-4` and `empty-21` agrees with this rule). Kind: layout.
Confidence: high.

### CPL-POS-002: The rectangles

- **Inputs:** `W`; `c`, `r` and `cw`; the lines of the header and of the footer (CPL-HF-001).
- **Behavior:**
  1. The width of all the columns is `cs = cw · c + 5 · (c − 1)`. The left edge of column 0 is
     `x0 = floor(W / 2) − floor(cs / 2)`.
  2. The background width `bw` is the largest of `cs` and the text widths of the lines of the header and
     of the footer.
  3. Each background covers `x` from `floor(W / 2) − floor(bw / 2) − 1` to
     `floor(W / 2) + floor(bw / 2) + 1`. Its colour is `80000000`.
  4. Let `y` be 10. A header with `h` lines has a background from `y − 1` to `y + 9 · h`. Its line `j`
     has its top at `y + 9 · j`. Then `y` becomes `y + 9 · h + 1`.
  5. The list has a background from `y − 1` to `y + 9 · r`.
  6. The cell of the row `q` in the column `p` has its left edge at `x0 + p · (cw + 5)` and its top edge
     at `y + 9 · q`. It is `cw` wide and 8 high, with the colour `20FFFFFF`.
  7. Then `y` becomes `y + 9 · r + 1`. A footer with `f` lines has a background from `y − 1` to
     `y + 9 · f`, and lines as in step 4.
- **Postconditions:**
  - The three backgrounds touch and do not overlap. They have the same width.
  - Only a drawn entry has a cell. The free places of the last column show only the background.
  - The overlay has no limit for its height and no scroll. With 20 rows and no header, the last pixel
    is at 189. A long header moves the rows out of the screen.
- **Edge cases:** with the value "Everywhere" of the option Text Background, the colour of a cell is
  black with the text background opacity (`client-chat.md`, CHAT-OPT-001). The backgrounds do not change.

Provenance: `source_suggested_black_box_confirmed` (CPL-EXP-001: each pixel of the scenes agrees with
these positions; the scene `hearts-change` with the option). Kind: layout. Confidence: high.

### CPL-POS-003: The order of the draw

- **Inputs:** a frame with the overlay.
- **Behavior:** the client draws the rows in the order of CPL-FILL-002. For each row it draws the cell,
  the head, the row name, the score and the latency icon, in this order. A later part covers an earlier
  part.
- **Postconditions:**
  - A row name that is too long for its column (CPL-ROW-002) stays visible in the next columns, because a
    cell is almost transparent. The head, the row name and the icon of the next columns are on top of it.
  - `client-crosshair.md`, CHR-ORD-001, states the order of the overlay and the other parts of the HUD.

Provenance: `source_suggested_black_box_confirmed` (CPL-EXP-001, scene `long-4`; `widths.png`). Kind:
layout. Confidence: high.

---

## 5. The row

### CPL-ROW-001: The head

- **Inputs:** the online mode of the `login` packet; the properties, the UUID and the hat of the entry.
- **Behavior:**
  1. With the online mode true, the client draws a head of 8 × 8 GUI units at the top left corner of each
     cell. With the online mode false, no row has a head.
  2. The head is the front of the face of the skin. When the hat of the entry is true, the front of the
     hat layer covers it.
  3. The skin is the one that a player with the UUID and the properties of the entry has
     (`client-player-render.md`, CPR-SKIN-004 and CPR-SKIN-005). CPL-ROW-004 states the choice of the vanilla
     client.
- **Postconditions:** a server cannot remove the head of one entry. A heading and a blank row have a head
  too. To hide it, a server gives the entry a signed skin whose face has one colour.
- **Edge cases:** the head is upside down when the world of the client has a player entity with the UUID of
  the entry and the name `Dinnerbone` or `Grumm`.

Provenance: `source_suggested_black_box_confirmed` (CPL-EXP-001, scenes `look`, `hat` and `upside-down`;
CPL-EXP-002 for the online mode false; `rows.png`, `states.png`). Kind: layout. Confidence: high.

### CPL-ROW-002: The row name

- **Inputs:** the display name, the profile name, the game mode and the team of the entry.
- **Behavior:**
  1. With a display name, the row name is the display name. The prefix, the suffix and the colour of the
     team do not apply to it.
  2. With no display name, the row name is the profile name. The prefix of the team is before it, and the
     suffix is after it. The colour of the team applies to the profile name, the prefix and the suffix.
  3. The row name of a spectator entry is italic.
  4. The left edge of the row name is the left edge of the cell plus `hw` (CPL-POS-001). Its top is the
     top of the cell.
  5. A part with no colour is white. The row name has a shadow (FONT-DRAW-001, step 3).
  6. The client draws the row name of a spectator entry with the alpha `90`, and each other row name with
     the alpha `FF`.
- **Postconditions:**
  - The row name is on one line. The client does not wrap it, cut it or make it smaller.
  - A row name that is too long continues below the latency icon of its cell, over the next column and
    out of the screen. The two texts are then on top of each other (CPL-POS-003).
  - Spaces at the start and at the end of a row name stay, and count for the width.
- **Edge cases:**
  - An empty display name is a display name. The row then shows no name, whatever the profile name is.
  - A line break shows as the glyph of U+000A, 9 GUI units wide.

Provenance: `source_suggested_black_box_confirmed` (CPL-EXP-001, scenes `look`, `order-team`, `long-1` and
`long-4`; `rows.png`, `widths.png`). Kind: layout. Confidence: high.

### CPL-ROW-003: The latency icon

- **Inputs:** the latency `l` of the entry, a signed 32-bit value.
- **Behavior:** the client draws one GUI sprite of 10 × 8 GUI units. Its left edge is `cw − 11` after the
  left edge of the cell. Its top is the top of the cell.

| `l` | Sprite | Picture |
|-----|--------|---------|
| below 0 | `icon/ping_unknown` | a red cross |
| 0 to 149 | `icon/ping_5` | five bars |
| 150 to 299 | `icon/ping_4` | four bars |
| 300 to 599 | `icon/ping_3` | three bars |
| 600 to 999 | `icon/ping_2` | two bars |
| 1000 and above | `icon/ping_1` | one bar |

- **Postconditions:** each row has a latency icon. No value of the packet removes it, also for a heading
  or a blank row.

Provenance: `source_suggested_black_box_confirmed` (CPL-EXP-001, scene `ping`; `rows.png`). Kind: layout.
Confidence: high.

### CPL-ROW-004: The skin that the vanilla client selects

- **Inputs:** the properties and the UUID of an entry.
- **Behavior:**
  1. The vanilla client uses the property `textures` only when it has a valid signature.
  2. The signature covers the property, not the entry. The same signed property gives the same head for each
     UUID and for each profile name.
  3. An entry with no such property has a default skin that depends only on the UUID. Read the UUID as four
     big-endian 32-bit words, and let `u` be the exclusive or of the words as a signed number. The index is
     `u mod 18`, from 0 to 17. The indexes 0 to 8 have the model type `slim`, and 9 to 17 have `wide`.

| Index | Skin | Index | Skin | Index | Skin |
|-------|------|-------|------|-------|------|
| 0, 9 | `alex` | 3, 12 | `kai` | 6, 15 | `steve` |
| 1, 10 | `ari` | 4, 13 | `makena` | 7, 16 | `sunny` |
| 2, 11 | `efe` | 5, 14 | `noor` | 8, 17 | `zuri` |

- **Postconditions:**
  - A server can show the head of one player in two rows with the signed property of this player.
  - A server can select the default head of a heading or of a blank row with its UUID.
- **Edge cases:** `client-player-render.md`, CPR-DEV-001, states the default skin of a client that is not the
  vanilla client.

Provenance: `source_suggested_black_box_confirmed` (CPL-EXP-001, scenes `look`, `hat` and `count-20`;
`rows.png`, `columns.png`). Kind: client agreement. Confidence: high.

---

## 6. The list objective

### CPL-SCORE-001: An objective with numbers

- **Inputs:** a list objective with the render type "integer"; the score; the number formats of the score
  and of the objective.
- **Behavior:**
  1. The client finds the score by the profile name. Two entries with the same profile name show the same
     score.
  2. The score text is the value in the number format of the score. With no such format, the number format
     of the objective applies. With neither, the text is the number in yellow, `FFFFFF55`.
  3. An entry with no score has no score text. The format "blank" gives an empty score text.
  4. `sw` is the largest value of `4 +` the text width of the score text, for all drawn entries whose
     score text is not empty. With no such entry, `sw` is 0.
  5. When `sw` is above 5, the client draws the score text. Its left edge is `hw + nw + 1 + sw − w` after
     the left edge of the cell.
- **Postconditions:**
  - A spectator entry shows no score. Its score counts for `sw`.
  - The score texts of a column have the same right edge.
- **Edge cases:** when `cw` has the limit `W − 50`, the score can be over the latency icon or over the next
  column.

Provenance: `source_suggested_black_box_confirmed` (CPL-EXP-001, scenes `score`, `score-none`,
`score-narrow` and `score-blank`; `rows.png`). Kind: layout. Confidence: high.

### CPL-SCORE-002: An objective with hearts

- **Inputs:** a list objective with the render type "hearts"; the value `v` of the score. An entry with no
  score has `v` = 0.
- **Behavior:**
  1. `sw` is 90. Let `xs` be `hw + nw + 1` after the left edge of the cell.
  2. The number of filled places is `g = ceil(v / 2)`. The number of places is `m = floor(max(v, 20) / 2)`.
     When `g` is 0 or below, the client draws nothing.
  3. The distance of two hearts is `d = floor(min(86 / m, 9))`.
  4. When `d` is above 3, the client draws the sprite `hud/heart/container`, 9 × 9 GUI units, at
     `xs + d · i` for each place `i` from 0. The number of these places is the larger of `g` and `m`.
  5. It then draws a full heart at each place `i` with `2 · i + 1 < v`, and a half heart at the place with
     `2 · i + 1 = v`. The sprites are `hud/heart/full` and `hud/heart/half`. From the place 10, they are
     `hud/heart/absorbing_full_blinking` and `hud/heart/absorbing_half_blinking`.
  6. When `d` is 3 or below, the client draws the text `multiplayer.player.list.hp` with `v / 2` as its
     argument, for example `30.0hp`. The centre of the text is the centre of the 90 GUI units.
  7. The colour of this text goes from red at `v` = 0 to green at `v` = 20. Let `t` be `min(v / 20, 1)`.
     Red is `floor(255 · (1 − t))`, green is `floor(255 · t)`, and blue is 0.
- **Postconditions:** a spectator entry shows no hearts. The number formats do not apply.
- **Edge cases:**
  - The hearts show up to `v` = 43. From `v` = 44 the text shows.
  - With an odd value above 20, the last place can go up to 4 GUI units after the 90 GUI units. The
    latency icon then covers a part of it.

Provenance: `source_suggested_black_box_confirmed` (CPL-EXP-001, scene `hearts`; `rows.png`). Kind: layout.
Confidence: high.

### CPL-SCORE-003: A change of the hearts

- **Inputs:** a change of `v` from the old value `o` while the overlay shows.
- **Behavior:**
  1. After a smaller value, the hearts blink for 20 client ticks: normal for 3, bright for 3, and again,
     with 3 bright parts. They are normal in the last 2 client ticks.
  2. After a larger value, the hearts blink for 10 client ticks: bright for 2, normal for 3, bright for 3
     and normal for 2.
  3. While the hearts are bright, the containers use `hud/heart/container_blinking`. The hearts of the
     value `o` show below the hearts of `v`, with the sprites `hud/heart/full_blinking` and
     `hud/heart/half_blinking`.
  4. For 21 client ticks after the change, `g` and `m` of CPL-SCORE-002 use the larger of `v` and `o`.
- **Postconditions:** the value `v` shows at once. When the player opens the overlay, no hearts blink.

Provenance: `source_suggested_black_box_confirmed` (CPL-EXP-001, scene `hearts-change`, one image for each
client tick, for the values 20 to 6, 2 to 13 and 40 to 6). Kind: layout. Confidence: high.

---

## 7. The header, the footer and the updates

### CPL-HF-001: The lines of the header and of the footer

- **Inputs:** the two texts of `tab_list`; `W`.
- **Behavior:**
  1. The client wraps each text at the width `W − 50`. The wrap is that of `client-tooltip.md`, section
     0.3.
  2. The left edge of a line is `floor(W / 2) − floor(w / 2)`, with the text width `w` of this line. The
     tops of the lines are those of CPL-POS-002.
  3. A part with no colour is white. The text has a shadow.
  4. An empty text gives no line and no background. A text is empty when its string with no styles is
     empty.
- **Postconditions:**
  - A line break starts a new line. Two line breaks give an empty line, 9 GUI units high.
  - A text that is only a line break gives two empty lines. A text that is only a space gives one empty
    line.
  - A line can be wider than the columns. The backgrounds then have its width, and the columns stay in the
    middle with their own width.
  - A word that is wider than `W − 50` continues on the next line.

Provenance: `source_suggested_black_box_confirmed` (CPL-EXP-001, scenes `tab-lines`, `tab-break`,
`tab-wrap`, `tab-long-word`, `tab-footer`, `tab-styled-empty` and `tab-zero`; `header.png`). Kind: layout.
Confidence: high.

### CPL-HF-002: The packet replaces both texts

- **Inputs:** `tab_list`.
- **Behavior:** the packet replaces the header and the footer together. An empty text removes that part.
- **Postconditions:** to change one part, a server must send the other part again.

Provenance: `source_suggested_black_box_confirmed` (CPL-EXP-001, scenes `tab-footer` and
`tab-styled-empty`). Kind: client agreement. Confidence: high.

### CPL-HF-003: What removes the header, the footer and the entries

- **Inputs:** an event of the connection.
- **Behavior:**

| Event | Header and footer | Entries |
|-------|-------------------|---------|
| the connection ends | removed | removed |
| the server sends the client to the configuration | removed | removed |
| the player respawns after a death | stay | stay |
| the player changes the dimension | stay | stay |
| the game mode of the player changes | stay | stay |

- **Postconditions:** a server that moves a player through a configuration must send the entries, the
  header and the footer again.

Provenance: `source_suggested_black_box_confirmed` (CPL-EXP-002 for the configuration; CPL-EXP-003 for the
other events). Kind: semantic. Confidence: high.

### CPL-UPD-001: An update shows in the next frame

- **Inputs:** a packet that changes an entry, a team, a score, the list objective, the header or the
  footer, while the overlay shows.
- **Behavior:** the next frame shows the picture that the new values give. The client calculates the
  order, the columns and the widths again.

| Change | Result |
|--------|--------|
| list order, game mode, team | the row moves to its new place |
| display name | the row keeps its place; the widths of all the columns can change |
| display name absent | the row shows the profile name with the team |
| latency | only the icon changes |
| hat | only the head changes |
| listed false, or a remove | the row goes away, and the later rows move up |
| listed true, or an add | the row comes at its place, and the later rows move down |

- **Postconditions:** there is no animation and no delay, except CPL-SCORE-003. All the changes of one
  packet show together.
- **Edge cases:** an entry that becomes not listed keeps its values. It has the same row when it becomes
  listed again.

Provenance: `source_suggested_black_box_confirmed` (CPL-EXP-001, scenes `update-start` to `update-remove`).
Kind: semantic. Confidence: high.

---

## 8. A made entry in the rest of the client

### CPL-SIDE-001: A made entry in the command suggestions

- **Inputs:** the entries; an input that suggests player names (`client-commands.md`, CCMD-SUG-001 and
  CCMD-SUG-004).
- **Behavior:** the client offers the profile name of each entry, listed or not listed. It does not offer
  the display name.
- **Postconditions:** an empty profile name gives no suggestion.

Provenance: `source_suggested_black_box_confirmed` (CPL-EXP-003; `side.png`). Kind: client agreement.
Confidence: high.

### CPL-SIDE-002: A made entry in the social interactions screen

- **Inputs:** the entries; the tab "All" of the social interactions screen.
- **Behavior:**
  1. The tab has one row for each entry, except the entry with the UUID of the account of this client. It
     does not matter whether the entry is listed.
  2. The row shows the head and the profile name. It does not show the display name.
  3. A removed entry keeps its row, with the state "Offline", when the client got a player entity with this
     UUID after the "add player". Each other removed entry loses its row.
  4. The number in the title of the tab counts each row.
- **Postconditions:**
  - A blank row and a heading of the overlay are rows of this screen too. With an empty profile name, the
    row has a head and the state "Online", with no name.
  - No field of an entry removes it from this screen.
  - A profile name that is blank, or that does not start with an ASCII letter, a digit or `_`, comes after
    the other names.

Provenance: `source_suggested_black_box_confirmed` (CPL-EXP-003; `side.png`). Kind: client agreement.
Confidence: high.

### CPL-SIDE-003: A made entry in the spectator menu

- **Inputs:** the entries; the menu "Teleport to Player" of a player in spectator mode.
- **Behavior:** the menu has one item for each listed entry that is not a spectator entry. The order is
  that of the UUIDs. The item shows the head, and the prompt shows the profile name.
- **Postconditions:** a heading and a blank row are items of this menu. The game mode spectator removes
  them from the menu. It also changes the row: the row name becomes italic and pale, and the row goes
  after the other entries of its list order.

Provenance: `source_suggested_black_box_confirmed` (CPL-EXP-003; `side.png`). Kind: client agreement.
Confidence: high.

### CPL-SIDE-004: A player entity with the UUID of a made entry

- **Inputs:** an entry; a later `add_entity` of the type `minecraft:player` with the same UUID.
- **Behavior:** the player entity takes the profile name and the skin of the entry.
- **Postconditions:**
  - An "add player" for the real player with this UUID does not change the profile name and the skin
    (CPL-ENT-001, step 2). The client shows the name and the skin of the made entry until
    `player_info_remove`.
  - A server must not give a made entry the UUID of a player. For a second row of a player, the server
    must use another UUID.

Provenance: `source_suggested_black_box_confirmed` (CPL-EXP-003). Kind: client agreement. Confidence: high.

### CPL-SIDE-005: A made entry and the chat

- **Inputs:** a made entry; `player_chat` with its UUID as the sender.
- **Behavior:** a made entry shows no message in the chat when it comes, changes or goes.
- **Postconditions:** the check of the sender in `client-chat.md`, CHAT-RECV-002, reads the entries. It thus
  passes for the UUID of a made entry.

Provenance: `source_suggested_black_box_confirmed` (CPL-EXP-003) for the behavior; the postcondition has the
label of CHAT-RECV-002. Kind: client agreement. Confidence: high.

---

## 9. Intentional deviations

### The list order −2147483648

- **Rule:** CPL-ORD-001, key 1.
- **Reference:** the vanilla client draws an entry with the list order −2147483648 above all the other
  entries, also above 2147483647.
- **Reason:** this value is the smallest one. The result comes from an overflow of a 32-bit number.
- **Visible to the client:** yes. The row is at the bottom.
- **Bug reference:** none.
- **Test:** a differential test does not use this value.

---

## 10. Experiments

The input files are in `tools/vanilla-server/experiments/player-list`. Its `README.md` gives the command
lines. `overlay_frames.py` holds the scenes.

### CPL-EXP-001: The picture

1. Connect the vanilla client through `inject-online.py` with a window of 1920 × 1080 pixels.
2. Hold the key of the player list, and send the marker of each scene.
3. Take an image after each marker.
4. For each image, calculate each pixel from the entries, the sprites and the font of the client jar.
5. Do the steps 1 to 4 with the GUI scales 4, 3 and 2.
6. Set the option Text Background to "Everywhere", and take an image.
7. Send the markers `name-16` and `name-17` in a new session.

Result: each pixel agrees with a difference of 17 or less of 255, which also the world behind the overlay
gives between two images. The calculation does not have the slanted glyphs of a spectator entry and the
glyph of the line break. The order of entries that are equal in all keys is different in each session. After
`name-17`, the client closes the connection.

### CPL-EXP-002: The offline mode and the configuration

1. Connect the vanilla client through `inject-reconfigure.py` to a server in offline mode.
2. Send the markers `count-0`, `count-1`, `count-21`, `look`, `score`, `long-1` and `made`.
3. Send the marker `reconfigure`, and hold the key again.

Result: no row has a head, and each row name starts at the left edge of its cell. After the configuration,
the overlay shows one row for the player, with no header and no footer.

### CPL-EXP-003: The states and the made entries

1. Connect the vanilla client through `inject-online.py` and send the marker `made`.
2. Hold the key. Press F1, then press F1 again.
3. Kill the player, then move it to the Nether and back. Hold the key after each step.
4. Hold the key and open the chat.
5. Type `/msg `, then `M` and `T`, in the chat.
6. Open the social interactions screen, then the spectator menu.
7. Send the markers `made-entity` and `made-real`.
8. Send the marker `transfer`, and hold the key.
9. Give the client the UUID of the own entry as its account, and connect it again.
10. Send the markers `made`, `made-entity` and `made-remove`. Open the social interactions screen after the
    first marker and after the last one.

Result: the results are those of CPL-SHOW-001, CPL-SHOW-002, CPL-HF-003 and the rules `CPL-SIDE`. In step 6,
the account has a different UUID, and the social interactions screen has a row for the own player. After step
10, it has no such row, and it has the row of `made-entity` with the state "Offline".

### CPL-EXP-004: The local world

1. Open a world in singleplayer, and hold the key.
2. Add an objective, and put it in the slot of the player list.
3. Remove the objective from the slot.
4. Give the client a header, then a second listed entry.

Result: the overlay shows only after step 2 and after the second entry of step 4. It does not show with
only the header.

---

## 11. Unresolved

None.
