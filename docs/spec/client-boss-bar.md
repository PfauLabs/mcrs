# Boss bars on the screen: behavioural specification

Version: see `assets/minecraft/version.json`.

This document states how the client draws the boss bars: the position, the sprites, the filled part
and its movement, the name, and the order. It also states what the three flags of a boss bar do to
the world: the darker world, the dense fog and the boss music. `display-packets.md`, section 5,
states the packet and what the client keeps from it.

The document does not prescribe an architecture.

## 0. Conventions

### 0.1 Terms

- **Boss bar**, **bar id**, **progress**: as `display-packets.md`, sections 0.1 and 5, define them.
- **Client tick**: as `display-packets.md`, section 0.1, defines it.
- **Frame**, **partial tick**: as `client-camera.md`, section 0.1, defines them.
- **GUI unit**, **W**, **H**, **paused**: as `client-chat.md`, section 0.1, defines them.
- **HUD**: as `client-hotbar.md`, section 0.1, defines it.
- **Hidden HUD**: as `client-health-hud.md`, section 0.1, defines it.
- **Level loading screen**: as `client-title-screen.md`, section 0.1, defines it.
- **Debug screen**: as `client-menu.md`, section 0.1, defines it.
- **GUI sprite**: as `client-gui-sprite.md`, section 0.1, defines it.
- **Text width** `w`: the width of a text in the units of its own font (FONT-WID-001).
- **Fog parameters** (`C`, `es`, `ee`, `rs`, `re`, `se`, `ce`), **camera medium**, `ramp`, `lerp`:
  as `client-fog.md`, section 0.1, defines them.
- **Stack**: the boss bars that the client draws in a frame, one below the other.
- **Shown progress** `s`: the progress that a frame draws. It is different from the progress of the
  packet while the bar moves (CBAR-MOVE-001).
- **World darkness** `D`: a value from 0 to 1 that the client keeps for the flag `0x01`.

`floor` rounds down.

### 0.2 Provenance, kind and observer

The labels of `registry.md`, section 0.3, apply. The kinds of rule are those of `README.md`,
section "Semantics, not accidents".

The observer of each rule is a player who sees the HUD and the world at a known GUI scale. A parity
test compares image values with a tolerance of `1/255`.

### 0.3 Artefacts cited

- `assets/minecraft/textures/gui/sprites/boss_bar/` of the client jar: 22 images. Each image has
  182 × 5 pixels.
- The directory `docs/spec/fixtures/client-boss-bar/`. Each image is an image of the vanilla
  client, or a part of it:
  - `measurements.json`: the measured pixels of the experiments of section 7;
  - `stack-scale-1.png`: a part of the top of the screen with `W` = 854, `H` = 480 and nine boss
    bars. The left edge of the image is the column 227 of the screen;
  - `stack-scale-2.png`: the screen with `W` = 427, `H` = 240 and nine boss bars;
  - `names.png`: a name with a colour, a name wider than the screen, an empty name;
  - `effect-icons.png`: two boss bars over the icons of the effects;
  - `order.png`: four boss bars below a wide sidebar, below the backdrop of a title, and below the
    open chat;
  - `player-list.png`: three boss bars below the player list and below a toast;
  - `debug-screen.png`: three boss bars below the debug screen;
  - `darkness.png`: the horizon and a room with block light, with `D` = 0 and with `D` = 1;
  - `fog.png`: the same view without and with the dense fog;
  - `music.png`: the End with the flag `0x02`.

### 0.4 ID prefixes

| Prefix | Subject |
|--------|---------|
| `CBAR-LIST` | the order of the boss bars |
| `CBAR-POS` | the position of the stack |
| `CBAR-DRAW` | the sprites, the filled part and the name |
| `CBAR-MOVE` | the movement of the filled part |
| `CBAR-STATE` | what removes the boss bars |
| `CBAR-SHOW` | when the HUD draws the boss bars |
| `CBAR-ORD` | the order of the draw |
| `CBAR-FLAG` | how the flags of several boss bars combine |
| `CBAR-DARK` | the darker world |
| `CBAR-FOG` | the dense fog |
| `CBAR-MUS` | the boss music |

### 0.5 Scope

Out of scope:

- the command `/bossbar`, the saved boss bars, and which entity has a boss bar;
- the packet (`display-packets.md`, section 5);
- the glyphs and the width of a text (`client-font.md`);
- the time and the size of the End flash;
- the choice, the fade and the playback of the music, except the condition of CBAR-MUS-001;
- the other parts of the HUD.

### 0.6 Constants

| Value | Data | Rule |
|-------|------|------|
| Size of a bar | 182 × 5 GUI units | CBAR-POS-001 |
| Top edge of the first bar; distance of two bars | 12; 19 GUI units | CBAR-POS-001 |
| Top edge of a name | 9 GUI units above its bar | CBAR-DRAW-003 |
| Limit of the stack | `floor(H / 3)` | CBAR-POS-002 |
| Time of a movement | 100 ms | CBAR-MOVE-001 |
| Change of `D` in a client tick | +0.05 up, −0.0125 down | CBAR-DARK-001 |
| Factors of the darker world | 0.7 red, 0.6 green, 0.6 blue | CBAR-DARK-002, CBAR-DARK-003 |
| Dense fog | start 10 blocks, end 96 blocks | CBAR-FOG-001 |

---

## 1. The stack

### CBAR-LIST-001: The order of the boss bars

- **Inputs:** the boss bars that the client knows.
- **Behavior:**
  1. The order of the boss bars is the order in which their bar ids arrived. The oldest bar is
     the first and is at the top.
  2. An add for a known bar id (DISP-BAR-006) replaces the values and keeps the place.
  3. An update of the name, the progress, the style or the flags does not change the order.
  4. After a remove, the later bars move up by one place in the next frame. An add after a remove of
     the same bar id puts the bar at the end.
- **Postconditions:** the client does not sort the bars by name, colour or progress.

Provenance: `source_suggested_black_box_confirmed` (`measurements.json`, part `order`). Kind:
semantic. Confidence: high.

### CBAR-POS-001: The position of a bar

- **Inputs:** the index `i` of a bar in the order of CBAR-LIST-001, from 0; `W`.
- **Behavior:**
  1. A bar has a width of 182 and a height of 5 GUI units.
  2. The left edge is `floor(W / 2) − 91`.
  3. The top edge is `12 + 19 · i`.
- **Postconditions:** the position does not change when a name is empty.
- **Edge cases:** with `W` = 427, the left edge is 122. The first three top edges are 12, 31 and 50.

Provenance: `source_suggested_black_box_confirmed` (`stack-scale-1.png`, `stack-scale-2.png`;
`measurements.json`, part `stack`). Kind: layout. Confidence: high.

### CBAR-POS-002: The bars that the screen does not show

- **Inputs:** the number `n` of boss bars; `H`.
- **Behavior:**
  1. The client always draws the first bar.
  2. The client draws each later bar `i` only when `12 + 19 · i < floor(H / 3)`.
- **Postconditions:**
  - The screen shows no sign for a bar that the client does not draw. A bar that the client does not
    draw shows after an earlier bar goes away.
  - A flag of a bar that the client does not draw has its result (CBAR-FLAG-001).
- **Edge cases:** the largest number of drawn bars is:

| `H` | Bars |
|-----|------|
| 240 | 4 |
| 266 | 4 |
| 267 | 5 |
| 480 | 8 |

Provenance: `source_suggested_black_box_confirmed` (`stack-scale-1.png`, `stack-scale-2.png`;
`measurements.json`, part `limit`). Kind: layout. Confidence: high.

---

## 2. The draw of one bar

### CBAR-DRAW-001: The sprites

- **Inputs:** the colour and the style of a boss bar (DISP-BAR-003, DISP-BAR-004); the number of
  filled columns `f` (CBAR-DRAW-002).
- **Behavior:** the client draws these GUI sprites at the position of CBAR-POS-001, in this order:
  1. `boss_bar/<colour>_background`, the full width;
  2. `boss_bar/<style>_background`, the full width, only for a style with notches;
  3. `boss_bar/<colour>_progress`, only the `f` left columns;
  4. `boss_bar/<style>_progress`, only the `f` left columns, only for a style with notches.
- **Postconditions:**
  - `<colour>` and `<style>` are the names of DISP-BAR-003 and DISP-BAR-004, for example
    `boss_bar/pink_background` and `boss_bar/notched_6_progress`.
  - The style `progress` has no sprite of its own.
  - The client cuts the sprites of the steps 3 and 4. It does not make them smaller. The notches
    thus keep their places.
  - Each pixel is the over blend of the sprites (`client-fog.md`, section 0.1) with the alpha of the
    sprite.
- **Edge cases:** with `f` = 0, the client draws the steps 1 and 2 only.

Provenance: `source_suggested_black_box_confirmed` (`stack-scale-1.png`; `measurements.json`, part
`stack`: each pixel of each colour and each style agrees with the images of the client jar). Kind:
layout. Confidence: high.

### CBAR-DRAW-002: The filled columns

- **Inputs:** the shown progress `s`.
- **Behavior:**
  1. When `s` is 0, `f` = 0.
  2. Else `f = 1 + floor(181 · s)`.
- **Postconditions:** each progress above 0 shows one column or more. Only the progress 1 shows 182
  columns.
- **Edge cases:** some values are:

| `s` | `f` |
|-----|-----|
| 0.001 | 1 |
| 0.005 | 1 |
| 0.006 | 2 |
| 0.5 | 91 |
| 0.994 | 180 |
| 0.995 | 181 |
| 0.999 | 181 |
| 1 | 182 |

Provenance: `source_suggested_black_box_confirmed` (`stack-scale-1.png`; `measurements.json`, part
`filled`). Kind: layout. Confidence: high.

### CBAR-DRAW-003: The name

- **Inputs:** the name of a boss bar with the text width `w`; `W`; the top edge `y` of its bar.
- **Behavior:**
  1. The client draws the name on one line, with one font unit for each GUI unit.
  2. The left edge of the name is `floor(W / 2) − floor(w / 2)`. The top edge is `y − 9`.
  3. A part of the name with no colour is white. A part with a colour in its style keeps that
     colour. The colour of the boss bar does not change the name.
  4. The name has a shadow (FONT-DRAW-001, step 3).
  5. The client draws no filled rectangle behind the name, with each value of the option Text
     Background (`client-chat.md`, CHAT-OPT-001).
- **Postconditions:**
  - The name of the first bar is at `y` = 3.
  - The client draws the name of a bar after the bar, and before the next bar.
  - A name that is wider than the screen continues past the two sides of the screen. The client
    does not wrap it and does not make it smaller.

Provenance: `source_suggested_black_box_confirmed` (`names.png`, with the value "Everywhere" of Text
Background; `measurements.json`, part `names`). Kind: layout. Confidence: high.

---

## 3. Movement

### CBAR-MOVE-001: The filled part moves to a new progress

- **Inputs:** a boss bar with the shown progress `s`; an update of the progress to `v`.
- **Behavior:**
  1. The client limits `v` to the range 0 to 1. A NaN becomes 0.
  2. At the update, let `a` be the shown progress of that moment.
  3. After the time `t` since the update, `s = lerp(min(t / 100 ms, 1), a, v)`.
- **Postconditions:**
  - The movement is linear and takes 100 ms, for a small change and for a large change.
  - `t` is real time, not a number of client ticks. `s` changes in each frame.
  - An update during a movement starts at the shown progress. The filled part does not jump.
- **Edge cases:** the progress of an add also has the limit of step 1.

Provenance: `source_suggested_black_box_confirmed` (`measurements.json`, part `movement`). `design`
for step 1, because the player sees such a value as a full bar or an empty bar (DISP-BAR-002). Kind:
semantic, and deviation for step 1 (section 6). Confidence: high.

### CBAR-MOVE-002: Changes without a movement

- **Inputs:** an add, or an update of the name or the style.
- **Behavior:**
  1. A new boss bar shows its progress at once.
  2. An add for a known bar id shows the new progress at once.
  3. A new name, a new colour and a new style show in the next frame.
  4. An update of the name, the style or the flags does not stop a movement and does not start it
     again.
- **Postconditions:** only the update of the progress moves the filled part.

Provenance: `source_suggested_black_box_confirmed` (`measurements.json`, part `movement`). Kind:
semantic. Confidence: high.

---

## 4. State, visibility and order

### CBAR-STATE-001: What removes the boss bars

- **Inputs:** an event of the connection.
- **Behavior:**

| Event | All boss bars | World darkness `D` |
|-------|---------------|--------------------|
| the operation "remove" of the last bar | removed | goes down (CBAR-DARK-001) |
| the connection ends | removed | 0 for the next connection |
| a configuration starts in the PLAY state | removed | goes down after the configuration |
| the player respawns after a death | stay | no change of CBAR-DARK-001 |
| the player changes the dimension | stay | no change of CBAR-DARK-001 |
| the game mode of the player changes | stay | no change of CBAR-DARK-001 |

- **Postconditions:** a server that moves a player through a configuration must send each boss bar
  again.

Provenance: `source_suggested_black_box_confirmed` for the boss bars and for the configuration
(`measurements.json`, part `states`). `design` for `D` = 0 at the start of a connection, because the
player sees another world with no boss. Kind: semantic, and deviation for `D` at the start of a
connection (section 6). Confidence: high.

### CBAR-SHOW-001: When the HUD draws the boss bars

- **Inputs:** a frame in a world, with one boss bar or more.
- **Behavior:** the HUD draws the stack in each frame, except while the HUD is hidden and while the
  level loading screen shows.
- **Postconditions:**
  - The boss bars show in each game mode, also in spectator mode.
  - An open screen and the debug screen do not hide the boss bars. They draw over them.
  - The flags have their result while the HUD is hidden (CBAR-FLAG-001).

Provenance: `source_suggested_black_box_confirmed` (`measurements.json`, part `states`;
`debug-screen.png`; the experiment of `client-hotbar.md`, CHB-HUD-003, for the level loading
screen). Kind: semantic. Confidence: high.

### CBAR-ORD-001: The order of the draw

- **Inputs:** a frame that draws the stack.
- **Behavior:** the client draws the stack in the order of CHR-ORD-001. A later part covers an
  earlier part where they overlap:
  1. the boss bars cover the icons of the effects;
  2. the scoreboard sidebar, the title, the chat and the player list cover the boss bars;
  3. the open screen, the toasts and the debug screen cover the boss bars.
- **Postconditions:** the position of the stack does not depend on the player list or on the debug
  screen. The client does not move the boss bars to a free place.

Provenance: `source_suggested_black_box_confirmed` (`effect-icons.png`; `order.png` for the sidebar,
the backdrop of the title and the chat; `player-list.png` for the player list and a toast;
`debug-screen.png`). Kind: layout. Confidence: high.

---

## 5. The flags

### CBAR-FLAG-001: The flags of several boss bars

- **Inputs:** the flags of all the boss bars that the client knows (DISP-BAR-005).
- **Behavior:** a flag is on when one boss bar or more has its bit. The results of the three flags
  are independent.
- **Postconditions:**
  - Two bars with the same flag have the result of one bar.
  - A bar that the client does not draw also counts (CBAR-POS-002).
  - The hidden HUD does not change the result.

Provenance: `source_suggested_black_box_confirmed` (`measurements.json`, parts `fog` and
`darkness`). Kind: semantic. Confidence: high.

### CBAR-DARK-001: The world darkness

- **Inputs:** the state of the flag `0x01`; the client ticks.
- **Behavior:**
  1. In each client tick in which the flag is on, `D = min(1, D + 0.05)`.
  2. In each client tick in which the flag is off, `D = max(0, D − 0.0125)`.
  3. `D` does not change while the game is paused and while the game is frozen (`command-tick.md`).
  4. A frame with the partial tick `p` uses `lerp(p, D of the tick before, D)`.
- **Postconditions:**
  - The world becomes dark in 20 client ticks. It becomes bright again in 80 client ticks.
  - A flag that changes before the end starts from the present `D`.
  - `D` also changes while a screen is open that does not pause the game.

Provenance: `source_suggested_black_box_confirmed` (`measurements.json`, part `darkness`). Kind:
semantic. Confidence: high.

### CBAR-DARK-002: The darker fog colour

- **Inputs:** the fog colour `C`; `D` of the frame.
- **Behavior:** when `D > 0`, the client changes the image values of `C`:
  1. red: `C.r · lerp(D, 1, 0.7)`;
  2. green: `C.g · lerp(D, 1, 0.6)`;
  3. blue: `C.b · lerp(D, 1, 0.6)`.
- **Postconditions:**
  - The change applies in each camera medium. It comes after CFOG-COL-002 and CEFX-FOG-003. It
    comes before the steps that make the colour brighter: CEFX-FOG-004 and CMFG-WATR-003, step 3.
  - The horizon, the clear colour and the fog become darker with `C`.
  - The colour of the sky disc does not change. Only the fog on the sky disc makes the sky darker:
    much at the horizon, little at the zenith.
- **Edge cases:** with `C` = `(176, 205, 255)` and `D` = 1, the colour is `(123, 123, 153)`.

Provenance: `source_suggested_black_box_confirmed` (`darkness.png`; `measurements.json`, parts
`darkness` and `medium`). Kind: semantic. Confidence: high.

### CBAR-DARK-003: The darker light

- **Inputs:** a colour `c` of the light map, the sum of the block light, the sky light and the
  ambient light; `D` of the frame.
- **Behavior:**
  1. Before the clamp to [0, 1], the client multiplies the red of `c` by `lerp(D, 1, 0.7)`, and the
     green and the blue by `lerp(D, 1, 0.6)`.
  2. Then the client does the clamp and the step of the option Brightness (`client-menu.md`,
     MENU-VAL-003, step 6).
- **Postconditions:**
  - All light becomes darker and a little red: the daylight, the light of a torch and the light of a
    dark place.
  - A light above 1 loses less than the factors, because the clamp comes after them.
  - The light levels of the blocks do not change. The server does not know `D`.

Provenance: `source_suggested_black_box_confirmed` (`darkness.png`; `measurements.json`, part
`light`; `assets/minecraft/shaders/core/lightmap.fsh` of the client jar gives the order of the
steps). Kind: semantic. Confidence: high.

### CBAR-FOG-001: The distances of the dense fog

- **Inputs:** the state of the flag `0x04`; the fog parameters of the frame.
- **Behavior:** while the flag is on and the camera medium is air, the client changes the distances
  after CFOG-ENV-001:
  1. `es = min(es, 10)`;
  2. `ee = min(ee, 96)`;
  3. `ce = ee`, with the new `ee`.
- **Postconditions:**
  - `rs`, `re` and `C` do not change. The dense fog has the fog colour of the place.
  - `se` has no observer, because the client draws no sky in the dense fog (CBAR-FOG-002).
  - With the values of the overworld, `es` stays 0 and `ee` becomes 96.
  - The result is complete in the first frame after the client knows the flag, and goes away in one
    frame. There is no fade.
  - In each other camera medium, and with blindness or darkness, the distances of CMFG-PRIO-001,
    step 3, apply. The flag does not change them.

Provenance: `source_suggested_black_box_confirmed` (`fog.png`; `measurements.json`, parts `fog` and
`medium`). Kind: semantic. Confidence: high.

### CBAR-FOG-002: No sky in the dense fog

- **Inputs:** the state of the flag `0x04`.
- **Behavior:** while the flag is on, the client draws no element of the sky: CFOG-SKY-001 to
  CFOG-SKY-003 and the sky of the End. This applies in each camera medium. The clear colour `C`
  shows in place of the sky, as CMFG-PRIO-001, step 7, states.
- **Postconditions:** the sun, the moon, the stars and the End flash do not show. The clouds that
  are farther than `ce` have the fog value 1, and they are not visible.

Provenance: `source_suggested_black_box_confirmed` (`fog.png`; `measurements.json`, parts `fog` and
`flash`). Kind: semantic. Confidence: high.

### CBAR-FOG-003: The light of the End flash in the dense fog

- **Inputs:** the state of the flag `0x04`; the light that the End flash adds to the sky light of
  the End.
- **Behavior:** while the flag is on, the client divides this light by 3.
- **Postconditions:** the ambient light of the End does not change. The flash is weaker, but the
  player sees it on the blocks.

Provenance: `source_suggested_black_box_confirmed` (`measurements.json`, part `flash`). Kind:
semantic. Confidence: high.

### CBAR-MUS-001: The condition of the boss music

- **Inputs:** the state of the flag `0x02`; the dimension of the local player.
- **Behavior:** the client selects the music of the sound event `minecraft:music.dragon` while the
  two conditions are true:
  - the flag is on;
  - the local player is in the dimension `minecraft:the_end`.
- **Postconditions:**
  - In each other dimension, the flag has no result.
  - The boss music replaces the music of the End at once. It does not wait for the end of the
    present music.

Provenance: `source_suggested_black_box_confirmed` (`music.png`; `measurements.json`, part `music`:
the toast of the music shows its name). Kind: semantic. Confidence: high.

---

## 6. Intentional deviations

### The world darkness of the connection before

- **Rule:** CBAR-STATE-001.
- **Reference:** the vanilla client keeps `D` when the connection ends. A player who leaves a world
  near a wither and joins another world sees that world dark for up to 80 client ticks.
- **Reason:** the other world has no boss with this flag. The value is a rest of the world before.
- **Visible to the client:** yes. The other world has its normal colours at once.
- **Bug reference:** none.
- **Test:** a differential test starts 80 client ticks after the join.

### A movement from a progress that is not in the range

- **Rule:** CBAR-MOVE-001, step 1.
- **Reference:** the vanilla client uses the value of the packet in the movement. After a NaN, the
  bar stays empty for each later update of the progress. Only an add shows a progress again. After a
  value above 1 or below 0, the filled part starts to move too late.
- **Reason:** one wrong value must not stop the bar. DISP-BAR-002 states what such a value shows.
- **Visible to the client:** yes. The filled part moves to the next progress.
- **Bug reference:** none.
- **Test:** a differential test accepts the difference for this input.

---

## 7. Experiments

The scenes are in `tools/vanilla-server/experiments/display-packets/scenes`. The input files are in
the directory above it. Its `README.md` gives the command lines.

### CBAR-EXP-001: Position, sprites, filled columns and names

1. Capture the scenes `bars_scale_1`, `bars_scale_2` and `bar_names`.
2. For each drawn bar, calculate each pixel from the images of the client jar.
3. Compare the result with the capture.

Result: each pixel agrees with a difference of 1 or less of 255.

### CBAR-EXP-002: The limit of the stack

1. Connect the vanilla client through the injector with `hud-frames.txt`. Use the GUI scale 2 and a
   frame with 854 × 532 pixels, thus `H` = 266.
2. Send the markers `bars-3` and `bars-4-more`.
3. Do the steps 1 and 2 again with a frame of 854 × 534 pixels, thus `H` = 267.

Result: the client knows seven bars. It draws 4 bars with `H` = 266, and 5 bars with `H` = 267.

### CBAR-EXP-003: Order and movement

1. Connect the vanilla client through the injector with `hud-frames.txt` and `hud-input.txt`.
2. Record the pixels of the row `y` = 13 of the first bar in each frame.

Result: the filled part moves with a constant speed and is at the new progress after 100 ms. A
second update at 50 ms starts at the shown progress. A bar that is added again stays at its place. A
bar that is removed and added goes to the end.

### CBAR-EXP-004: States

1. Capture the scenes `hud_states`, `hud_order`, `bar_order`, `session_1` and `session_2`.
2. Connect the vanilla client through `inject-reconfigure.py` with `hud-frames.txt`. Send the
   markers `bars-3` and `dark-b`, then the marker `reconfigure`.
3. Connect the vanilla client through the injector with `hud-list-input.txt`. Hold the key of the
   player list. Then open the debug screen.

Result: the results are those of CBAR-STATE-001, CBAR-SHOW-001 and CBAR-ORD-001.

### CBAR-EXP-005: World darkness

1. Capture the scenes `bar_darkness`, `bar_darkness_day` and `bar_darkness_pause`.
2. Read the colour of the horizon, of the zenith, of a wall with block light and of a wall with
   daylight.

Result: the colours give `D` = 0.05 for each tick up and 0.0125 for each tick down. A pause of 200
ticks does not change `D`. A frozen game does not change `D`.

### CBAR-EXP-006: Dense fog in air

1. Connect the vanilla client through the injector with `hud-frames.txt` and `hud-input.txt`.
2. Read the colour of the five black posts, with the flag `0x04` and without it.

Result: the fog values agree with a start of 0 and an end of 96. The sky has the colour `C`.

### CBAR-EXP-007: Dense fog and world darkness in other conditions

1. Add a data pack in which the overworld has the fog start 40, the fog end 200 and the fog end 200
   for water.
2. Connect the vanilla client through the injector with `hud-medium-input.txt`.
3. Connect the vanilla client through the injector with `hud-darkness-input.txt`. Set the option
   `options.darknessEffectScale` to 0.
4. Connect the vanilla client through the injector with `hud-blindness-input.txt`. Set the render
   distance to 16.

Result: in air, the flag `0x04` gives the start 10 and the end 96. In water, in lava, with darkness
and with blindness, the flag changes no distance. This is also true in the last 20 ticks of
blindness, where the distances go back to those of air. With night vision and `D` = 1, the blue
channel of `C` is 255. In lava, `D` = 1 gives `C` = `(107, 15, 0)`.

### CBAR-EXP-008: The End

1. Connect the vanilla client through the injector with `hud-frames.txt` and `hud-end-input.txt`.
   Set the option "Music Toast" to show a toast.
2. Read the colour of the white wall with the End flash and without it, with the flag `0x04` and
   without it.
3. Do the marker `music-c` again in the overworld.

Result: the flag `0x04` divides the light of the flash by 3. In the End, the toast shows the boss
music. In the overworld, no toast of the boss music shows.

---

## 8. Unresolved

None.
