# Titles on the screen: behavioural specification

Version: see `assets/minecraft/version.json`.

This document states how the client draws the title and the subtitle: the position, the size, the
colour, the opacity in each part of a title show, and the backdrop. It also states when the ticks of
a title show count, and what removes a title. `display-packets.md`, section 2, states the packets
and what the client keeps from each packet.

The document does not prescribe an architecture.

## 0. Conventions

### 0.1 Terms

- **Title**, **subtitle**, **title times**, **title show**: as `display-packets.md`, section 0.1,
  defines them. The **fade-in**, the **stay** and the **fade-out** are the three title times
  (DISP-TTL-002).
- **Client tick**: as `display-packets.md`, section 0.1, defines it.
- **Frame**, **partial tick**: as `client-camera.md`, section 0.1, defines them.
- **GUI unit**, **W**, **H**, **paused**: as `client-chat.md`, section 0.1, defines them.
- **HUD**: as `client-hotbar.md`, section 0.1, defines it.
- **Hidden HUD**: as `client-health-hud.md`, section 0.1, defines it.
- **Level loading screen**: as `client-title-screen.md`, section 0.1, defines it.
- **Text width** `w`: the width of a text in the units of its own font (FONT-WID-001).
- **Opacity** `o`: the alpha of the title and the subtitle in a frame, from 0 to 255.
- **Backdrop**: a filled rectangle behind a text.
- **Text Background**, **Text Background Opacity** `tbo`: the options of CHAT-OPT-001.

`floor` rounds down. `trunc` removes the fraction.

### 0.2 Provenance, kind and observer

The labels of `registry.md`, section 0.3, apply. The kinds of rule are those of `README.md`,
section "Semantics, not accidents".

The observer of each rule is a player who sees the HUD at a known GUI scale.

### 0.3 Artefacts cited

The directory `docs/spec/fixtures/client-title/` has these files. Each image is an image of the
vanilla client with 854 × 480 pixels and the GUI scale 2. Thus `W` is 427 and `H` is 240.

- `measurements.json`: the measured pixels of the experiments of section 7;
- `layout.png`: a title and a subtitle without a backdrop;
- `backdrop.png`: a title and a subtitle with the value "Everywhere" of Text Background and the
  opacity 0.5;
- `wide.png`: a title and a subtitle that are wider than the screen;
- `order.png`: a title with the sidebar, the chat, two boss bars and the icons of effects.

Two images of `docs/spec/fixtures/client-boss-bar/` also show a title: `order.png` and
`player-list.png`. `client-boss-bar.md`, section 0.3, describes them.

### 0.4 ID prefixes

| Prefix | Subject |
|--------|---------|
| `CTTL-POS` | the position, the size and the colour |
| `CTTL-BACK` | the backdrop |
| `CTTL-FADE` | the opacity |
| `CTTL-TIME` | the ticks of a title show |
| `CTTL-STATE` | what removes a title |
| `CTTL-SHOW` | when the HUD draws a title |
| `CTTL-ORD` | the order of the draw |

### 0.5 Scope

Out of scope:

- the commands and the packets (`display-packets.md`, section 2);
- the text of the action bar (`client-chat.md`, CHAT-RECV-005);
- the glyphs and the width of a text (`client-font.md`);
- the other parts of the HUD.

### 0.6 Constants

| Value | Data | Rule |
|-------|------|------|
| Anchor | (`floor(W / 2)`, `floor(H / 2)`) | CTTL-POS-001 |
| Scale and top edge of the title | 4; 40 GUI units above the anchor | CTTL-POS-001 |
| Scale and top edge of the subtitle | 2; 10 GUI units below the anchor | CTTL-POS-001 |
| Border of the backdrop | 2 font units on each side | CTTL-BACK-001 |
| Smallest opacity that draws a text | 26 of 255 | CTTL-FADE-002 |
| Start values of the title times | 10, 70 and 20 client ticks | DISP-TTL-002 |

---

## 1. Position and colour

### CTTL-POS-001: The position and the size

- **Inputs:** a title or a subtitle with the text width `w`; `W` and `H`.
- **Behavior:**
  1. The anchor is the point (`floor(W / 2)`, `floor(H / 2)`).
  2. Each text has a scale `k`: 4 for the title, 2 for the subtitle. One font unit then covers
     `k` × `k` GUI units.
  3. The left edge of the text is `k · floor(w / 2)` GUI units to the left of the anchor.
  4. The top edge of the title is 40 GUI units above the anchor. The top edge of the subtitle is
     10 GUI units below the anchor.
- **Postconditions:**
  - The line of a text has a height of 9 font units. The title thus covers 36 GUI units, from
    `−40` to `−4`. The subtitle covers 18 GUI units, from `10` to `28`.
  - A text with an odd width has its centre to the right of the anchor by `k / 2` GUI units.
  - The position of the title does not depend on the subtitle. The title without a subtitle does
    not move.
- **Edge cases:** with `W` = 427 and `H` = 240, the title `Title` (`w` = 21) starts at (173, 80).
  The subtitle `Subtitle` (`w` = 37) starts at (177, 130).

Provenance: `source_suggested_black_box_confirmed` (`layout.png`; `measurements.json`, part
`layout`). Kind: layout. Confidence: high.

### CTTL-POS-002: A text that is wider than the screen

- **Inputs:** a title or a subtitle that is wider than `W`.
- **Behavior:** the client must draw the text on one line, with the same scale. The client must not
  wrap the text and must not make it smaller.
- **Postconditions:** the two ends of the text are outside the screen. The centre of the text stays
  at the anchor.

Provenance: `source_suggested_black_box_confirmed` (`wide.png`). Kind: layout. Confidence: high.

### CTTL-POS-003: The colour and the shadow

- **Inputs:** a title or a subtitle; the opacity `o` of CTTL-FADE-001.
- **Behavior:**
  1. A part of the text with no colour is white. A part with a colour in its style keeps that
     colour, for the title and for the subtitle.
  2. Each text has a shadow (FONT-DRAW-001, step 3). The shadow offset is one font unit, thus 4 GUI
     units for the title and 2 for the subtitle.
  3. Each channel of the shadow colour is `floor(c / 4)`, where `c` is the channel of the text
     colour. The shadow of a white text is `(63, 63, 63)`.
  4. The text and the shadow have the alpha `o / 255`.

Provenance: `source_suggested_black_box_confirmed` (`layout.png`; `measurements.json`, part
`colour`). Kind: layout. Confidence: high.

---

## 2. Backdrop

### CTTL-BACK-001: The backdrop of a title

- **Inputs:** a title or a subtitle that shows; the options Text Background and Text Background
  Opacity; the opacity `o`.
- **Behavior:**
  1. With the value "Chat" of Text Background, the client draws no backdrop.
  2. With the value "Everywhere", the client draws one backdrop for each of the two texts, behind
     the text.
  3. The backdrop starts 2 font units to the left of the text and 2 font units above it. It has a
     width of `w + 4` font units and a height of 13 font units.
  4. One font unit of the backdrop has the scale `k` of its text.
  5. The backdrop is black with the alpha `tbo · o / 255`.
- **Postconditions:**
  - The backdrop of the title is from `−48` to `+4` GUI units around the anchor on the y axis. The
    backdrop of the subtitle is from `6` to `32`. The two backdrops do not overlap.
  - The backdrop fades in and fades out with its text.
- **Edge cases:** the client must not draw a backdrop for a text with the width 0, for example for
  an empty subtitle.

Provenance: `source_suggested_black_box_confirmed` for the behaviour (`backdrop.png`;
`measurements.json`, part `backdrop`). `design` for the edge case, because a player has no text to
read there. Kind: layout, and deviation for the edge case (section 6). Confidence: high.

---

## 3. Opacity

### CTTL-FADE-001: The opacity in a title show

- **Inputs:** the title times `in`, `stay` and `out`; the ticks `r` that are left of the title show
  (CTTL-TIME-001); the partial tick `p`, from 0 to 1.
- **Behavior:**
  1. Let `T = in + stay + out` and `t = r − p`.
  2. In the fade-in, `r > stay + out`: `o = trunc(255 · (T − t) / in)`.
  3. In the fade-out, `r ≤ out`: `o = trunc(255 · t / out)`.
  4. In the stay, each other `r`: `o = 255`.
  5. The client limits `o` to the range 0 to 255.
- **Postconditions:**
  - The opacity is linear in time. It changes in each frame, not only in each client tick.
  - The title and the subtitle have the same opacity.
  - With `in` = 0, the title is opaque in its first frame. With `out` = 0, it is opaque until the
    title show ends.

Provenance: `source_suggested_black_box_confirmed` (`measurements.json`, parts `fade` and
`fade_frames`). Kind: semantic. Confidence: high.

### CTTL-FADE-002: The smallest opacity that shows

- **Inputs:** the opacity `o` of a frame.
- **Behavior:** the client must not draw the text and its shadow when `o` is less than 26. The
  backdrop has no such limit.
- **Postconditions:** a title appears with about one tenth of its opacity at the start of the
  fade-in. It goes away from the same opacity at the end of the fade-out.

Provenance: `source_suggested_black_box_confirmed` (`measurements.json`, part `fade`: the text does
not show with the opacities 12 and 25, and shows with 38; `assets/minecraft/shaders/core/` of the
client jar gives the limit 0.1). Kind: semantic. Confidence: high.

---

## 4. Time

### CTTL-TIME-001: The count of a title show

- **Inputs:** a title show with the ticks `r` that are left.
- **Behavior:**
  1. At the start of a title show, `r = in + stay + out`.
  2. In each client tick, `r` decreases by 1, but not while the game is paused.
  3. When `r` becomes 0, the title show ends. The client then removes the title and the subtitle
     (DISP-TTL-001).
- **Postconditions:**
  - The count continues while a screen is open that does not pause the game, for example the chat
    screen.
  - The count continues while the game is frozen (`command-tick.md`).
  - The count continues while the HUD is hidden and while the level loading screen shows. The title
    can thus end before the player sees it.
  - While the game is paused, the opacity does not change.

Provenance: `source_suggested_black_box_confirmed` for the pause, for an open screen and for the
frozen game (`measurements.json`, part `clock`). `source_suggested_black_box_confirmed` for the
level loading screen, by the experiment of `client-hotbar.md`, CHB-HUD-003. Kind: semantic.
Confidence: high.

### CTTL-TIME-002: A packet in a title show

- **Inputs:** a title show; a `set_title_text`, `set_subtitle_text` or `set_titles_animation`.
- **Behavior:**
  1. A new title starts again at `r = in + stay + out`, thus also with a new fade-in (DISP-TTL-001).
  2. A new subtitle replaces the old subtitle at once. It does not change `r` or the opacity.
  3. New title times start the title show again with the new `r` (DISP-TTL-002).
- **Postconditions:** a server that wants a fixed end must not send title times in a title show.

Provenance: `source_suggested_black_box_confirmed` (`measurements.json`, part `states`;
`docs/spec/fixtures/display-packets/client-reactions.json`, case `times-in-show-2`). Kind: semantic.
Confidence: high.

### CTTL-TIME-003: Title times with the sum 0

- **Inputs:** the title times 0, 0 and 0.
- **Behavior:**
  1. A new title starts no title show. The client draws nothing.
  2. When the title times become 0 in a title show, the title show ends at once.
  3. In each of these cases, the subtitle stays. The client shows it with the next title.
- **Postconditions:** title times that arrive later do not show the title of step 1 or step 2. Only
  a new title starts a title show.

Provenance: `source_suggested_black_box_confirmed` (`measurements.json`, part `states`). Kind:
semantic. Confidence: high.

### CTTL-TIME-004: Large title times

- **Inputs:** title times whose sum is larger than 2147483647.
- **Behavior:** the client must use the exact sum. The title shows with its fade-in and its stay.
- **Postconditions:** a server can send the stay 2147483647 for a title that does not end.

Provenance: `design`, because a server uses a very large stay for a title without an end. Kind:
deviation (section 6). Confidence: high.

---

## 5. State and visibility

### CTTL-STATE-001: What removes a title

- **Inputs:** an event of the connection.
- **Behavior:**

| Event | Title and subtitle | Title times |
|-------|--------------------|-------------|
| the title show ends | removed | stay |
| `clear_titles` | removed | DISP-TTL-004 |
| the connection ends | removed | 10, 70 and 20 |
| a configuration starts in the PLAY state | removed | 10, 70 and 20 |
| the player respawns after a death | stay | stay |
| the player changes the dimension | stay | stay |
| the game mode of the player changes | stay | stay |

- **Postconditions:** a world that the player joins later starts with no title, no subtitle and the
  start values of the title times.

Provenance: `source_suggested_black_box_confirmed` (`measurements.json`, parts `states` and
`session`). Kind: semantic. Confidence: high.

### CTTL-SHOW-001: When the HUD draws a title

- **Inputs:** a frame in a world, in a title show.
- **Behavior:** the HUD draws the title and the subtitle, except while the HUD is hidden and while
  the level loading screen shows.
- **Postconditions:**
  - The title shows in each game mode, also in spectator mode.
  - An open screen does not hide the title. The screen draws over it. The dark background of a
    screen makes the title darker.
- **Edge cases:** a subtitle without a title does not show (DISP-TTL-001).

Provenance: `source_suggested_black_box_confirmed` (`measurements.json`, part `states`). Kind:
semantic. Confidence: high.

### CTTL-ORD-001: The order of the draw

- **Inputs:** a frame that draws a title.
- **Behavior:** the client draws the title in the order of CHR-ORD-001. A later part covers an
  earlier part where they overlap:
  1. the title and its backdrop cover the boss bars and the scoreboard sidebar;
  2. the chat and the player list cover the title;
  3. the open screen covers all the parts of the HUD.
- **Postconditions:** the background of a chat line makes a title behind it darker.

Provenance: `source_suggested_black_box_confirmed` (`order.png` for the sidebar and the chat;
`order.png` for a boss bar and `player-list.png` for the player list, the two of
`docs/spec/fixtures/client-boss-bar/`;
`measurements.json`, part `states`, for the open screen). Kind: layout. Confidence: high.

---

## 6. Intentional deviations

### The sum of the title times

- **Rule:** CTTL-TIME-004.
- **Reference:** the vanilla client adds the times in 32 bits. A sum above 2147483647 becomes
  negative, and the title does not show.
- **Reason:** the result is an overflow. A server that sends the largest stay wants a title that
  stays.
- **Visible to the client:** yes. The player sees a title that the vanilla client does not show.
- **Bug reference:** none.
- **Test:** a differential test accepts the difference for this input.

### The backdrop of an empty text

- **Rule:** CTTL-BACK-001, edge case.
- **Reference:** with the value "Everywhere", the vanilla client draws a backdrop also for an empty
  text. The backdrop has a width of 4 font units.
- **Reason:** the backdrop makes a text easier to read. There is no text.
- **Visible to the client:** yes. A small dark rectangle does not show below a title that a server
  sends with an empty subtitle.
- **Bug reference:** none.
- **Test:** a differential test accepts the difference for this input.

---

## 7. Experiments

The scenes are in `tools/vanilla-server/experiments/display-packets/scenes`. The input files are in
the directory above it. Its `README.md` gives the command lines.

### CTTL-EXP-001: Position, colour and backdrop

1. Capture the scenes `title_layout`, `title_background_half` and `title_background_full`.
2. Measure the edges of the texts and of the backdrops in pixels.

Result: the edges are those of CTTL-POS-001 and CTTL-BACK-001. Each edge is exact to one pixel. An
empty subtitle has a backdrop of 8 × 26 GUI units.

### CTTL-EXP-002: Opacity for each client tick

1. Capture the scenes `title_fade_in` and `title_fade_out`. Each scene has a fade of 1000 ticks and
   a capture after each 52 ticks.
2. Read the colour of a white pixel of the title.

Result: the opacity changes by the same amount between two captures. The text does not show with an
opacity of 25 or less.

### CTTL-EXP-003: Opacity in each frame

1. Connect the vanilla client through the injector with `hud-frames.txt`.
2. Send the marker `titles-fade`. It has the title times 20, 0 and 20.
3. Record the colour of one pixel of the title in each frame.

Result: the opacity changes in each frame between two client ticks.

### CTTL-EXP-004: The count and the states

1. Capture the scenes `title_clock` and `hud_states`.
2. Capture the scenes `session_1` and `session_2` in one run of the client.

Result: 200 ticks behind a screen that pauses a local world do not count. 200 ticks behind a screen
that does not pause it count, and 200 ticks of a frozen game count. The title stays after a respawn
and after a change of dimension. The second world of the client starts with no title. A title there
shows after 52 ticks and does not show after 104 ticks.

### CTTL-EXP-005: The start of a configuration

1. Connect the vanilla client through `inject-reconfigure.py` with `hud-frames.txt`.
2. Send the marker `titles`, then the marker `reconfigure`.
3. After the client is in the world again, send the marker `title-after`.

Result: the title and the subtitle do not show after the configuration. The new title has no
subtitle. It shows after 90 ticks and does not show after 110 ticks.

---

## 8. Unresolved

None.
