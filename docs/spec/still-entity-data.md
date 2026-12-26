# Data of still entities: behavioural specification

Version: see `assets/minecraft/version.json`.

This document states the entity data and the spawn data of the entity kinds that do not move on
their own. These are the three displays, the interaction, the two item frames, the painting and the armor
stand. It states each entry, the values that the client shows, the packets of the spawn and of a change, and the
tracking data. A server can place such an entity with no vanilla behaviour.

`entity-tracking.md` states the spawn bundle, the updates and the serializer ids.
`client-entities.md` states the interpolation of a position and the boxes. This document refers
to the rules of these documents by id. The behaviour of the server for a use, an attack, a drop, a
block support, a command and a save is out of scope.

## 0. Conventions

### 0.1 Terms

- **Server**, **client**, **viewer**, **spawn bundle**: as `entity-tracking.md`, section 0.1,
  defines them.
- **Display**: an entity of the type `minecraft:block_display`, `minecraft:item_display` or
  `minecraft:text_display`.
- **Item frame**: an entity of the type `minecraft:item_frame` or `minecraft:glow_item_frame`.
- **Painting**: an entity of the type `minecraft:painting`. Section 7.2 states its rules. The rules for
  a still kind do not apply to it.
- **Still kind**: a display, the interaction (`minecraft:interaction`), an item frame, or the
  armor stand (`minecraft:armor_stand`).
- **Entry**: one value of the entity data, with its index (TRK-DATA-001).
- **Client tick**: one tick of the entity on the client (CENTS-TICK-001).
- **Shown value**: the value of an entry, or of a part of it, that the client draws in a frame.
- **Transformation**: the translation, the left rotation, the scale and the right rotation of a
  display. The client applies the right rotation first, then the scale, then the left rotation, then
  the translation.
- **Transition**: the time in which the shown values of a display change from old values to new
  values (SED-DSP-003).
- **Frame cell**: the block position that an item frame occupies.
- **Front**: the direction in which the picture of an item frame points. The support block of an
  item frame is on the opposite side of the frame cell.

### 0.2 Provenance

- `black_box_confirmed`: shown by a game-produced artefact that is cited by path.
- `source_suggested_black_box_confirmed`: taken from the reference implementation, and consistent
  with an artefact that is cited by path.
- `source_suggested`: taken from the reference implementation, with no artefact of this version.
  The confidence is at most medium.
- `unresolved`: not decided. Section 10 collects these items.

Each rule states its kind, as `docs/spec/README.md` defines it.

### 0.3 Artefacts cited

The directory `docs/spec/fixtures/still-entity-data/` holds the artefacts of the scenes in
`tools/scenes-still-entities/`. Section 9 states the scenes. The word "fixture" and a file name refer
to a file of that directory.

| File | Content |
|------|---------|
| `types.json` | the type data and each entry of the still kinds and of `minecraft:pig`: index, serializer id, default value, bytes of the default value |
| `defaults.json`, `defaults.png` | the state on the client after `add_entity` alone |
| `add_and_data.json` | the state on the client after `add_entity` and `set_entity_data` |
| `row_left.png`, `row_right.png`, `frames_south_east.png`, `frames_north_west_down.png` | frames of the same scene |
| `interpolation.json` | the shown values of displays in each client tick of a transition |
| `spawn_packets.json`, `spawned.json`, `teleport.json` | the packets of a vanilla server for each saved value and each change, and the state on the client |
| `text.png`, `block_looks.png`, `culling.png`, `culling_in_view.png`, `billboard.png`, `billboard_side.png` | frames that show the effect of one entry |
| `names.png`, `crosshair_name.png`, `see_through.png`, `default_background.png`, `view_range.png`, `frames_night.png` | frames of a player in creative mode, with the interface |
| `teleport_duration.json` | a display that gets a new teleport duration and an equal target in a movement |
| `view_range_half.png` | a frame with the client option for the distance of entities at 0.5 |
| `default_background_option.png` | a frame with the client option for the text background at 100 % for all texts |
| `use.json`, `frame_map.png` | the use and the attack of an interaction, and item frames with a map |

In `spawn_packets.json`, a value with the kind `other` is a value that the file does not decode.
`spawned.json` shows its result.

### 0.4 ID prefixes

| Prefix | Subject |
|--------|---------|
| `SED-TRK` | tracking data and size |
| `SED-SPN` | `add_entity` and the spawn bundle |
| `SED-NET` | the packets of a change |
| `SED-BAS` | the entries that all entities have |
| `SED-DSP` | the displays |
| `SED-INT` | the interaction |
| `SED-FRM` | the item frames |
| `SED-PNT` | the painting |
| `SED-ARM` | the armor stand |

## 1. Tracking data and size

**SED-TRK-001** (`black_box_confirmed`, wire, confidence high). The type data (TRK-TYPE-001) of the
still kinds has these values. The fixture `types.json` gives them.

| Kind | Range in chunks | Update interval in ticks | Sends velocity | Width × height | Eye height | Fire immune |
|------|-----------------|--------------------------|----------------|----------------|------------|-------------|
| `block_display`, `item_display`, `text_display` | 10 | 1 | yes | `0 × 0` | 0 | no |
| `interaction` | 10 | 3 | yes | `0 × 0` | 0 | no |
| `item_frame`, `glow_item_frame` | 10 | none | no | `0.5 × 0.5` | 0 | no |
| `armor_stand` | 10 | 3 | yes | `0.5 × 1.975` | 1.7775 | no |

The size of the type is not the entity box of the interaction (CENTS-DATA-006) and of an item frame
(SED-FRM-003). The small flag and the marker flag change the box of an armor stand (CENTS-DATA-005).

**SED-TRK-002** (`black_box_confirmed`, semantic, confidence high). The update interval "none" means
that an item frame gets no periodic update (TRK-UPD-001). A vanilla server thus sends no periodic
move with a zero delta for it. The server must send a change of the frame cell or of an entry
in the tick of the change.

**SED-TRK-003** (`source_suggested_black_box_confirmed`, client agreement, confidence high). The
client does not move an entity of a still kind with its velocity. The client does not apply gravity
to it, also when the entry 5 (SED-BAS-001) is false. Thus an entity in the air stays at the position
of the last position packet. The same is true for `minecraft:pig`. Fixtures: `add_and_data.json`,
`spawn_packets.json` and `spawned.json`.

**SED-TRK-004** (`black_box_confirmed`, client agreement, confidence high). The client does not
remove an item frame that has no support block. Only `remove_entities` ends it on the client.
Fixture: `add_and_data.json`.

## 2. The spawn

**SED-SPN-001** (`source_suggested_black_box_confirmed`, wire, confidence high). The server must fill
the fields of `add_entity` (TRK-SPN-002) as this table states.

| Kind | Position | Yaw and pitch | Head yaw | Data |
|------|----------|---------------|----------|------|
| display | the position | the rotation of the display (SED-DSP-006) | 0; no effect | 0 |
| `interaction` | the bottom centre of the entity box | no visible effect | 0; no effect | 0 |
| item frame | the frame cell, as three integers | no effect; SED-FRM-002 gives the vanilla values | 0; no effect | the id of the front (SED-FRM-001) |
| `armor_stand` | the bottom centre of the entity box | the yaw of the body and of the head; the pitch is 0 | the same value as the yaw | 0 |

Fixtures: `spawn_packets.json`, `add_and_data.json`.

**SED-SPN-002** (`black_box_confirmed`, client agreement, confidence high). The client gives an armor
stand the yaw of `add_entity` as its body yaw and its head yaw. It ignores the field "head yaw" of
the packet. This rule replaces CENTS-LIFE-001, item 5, for the armor stand. A pig follows
CENTS-LIFE-001: the field "head yaw" gives both values. Fixture: `add_and_data.json`.

**SED-SPN-003** (`black_box_confirmed`, wire, confidence high). The server sends in the spawn bundle
only the entries that differ from their default (TRK-SPN-001, item 2). An entity with no such entry
has no `set_entity_data` in its bundle. The client uses the default of each absent entry.
A display, an interaction and an item frame with its front to the south need no entry. Fixture:
`spawn_packets.json`.

**SED-SPN-004** (`black_box_confirmed`, client agreement, confidence high). The client shows an entity
of each still kind correctly after `add_entity` and `set_entity_data` alone. It needs no health
entry, no `update_attributes` and no other packet. The same is true for `minecraft:pig`.

- The default of the entry 9 (health) of a living entity is 1.0 on the wire.
- At the add, the client gives the entry the maximum health of the type instead. It is 20 for an
  armor stand and 10 for a pig.
- Thus the entity is not dying (CENTS-DEATH-001).

Fixtures: `defaults.json`, `add_and_data.json`.

**SED-SPN-005** (`source_suggested_black_box_confirmed`, semantic, confidence high). The server can
omit the health entry of an armor stand or of a mob when it keeps no health for the entity. When it
sends the entry, the value must be more than 0. A value of 0 or less makes the entity die on the
client (CENTS-DEATH-001). The server must send `update_attributes` only for an attribute that
differs from the default of the type (TRK-DATA-004), for example a different `minecraft:scale`.

## 3. A change of an entry

**SED-NET-001** (`black_box_confirmed`, wire, confidence high). A change of one or more entries in a
tick puts one `set_entity_data` on the wire (TRK-DATA-005). The packet has only the entries that
changed. An assignment of an equal value sends nothing, with the exception of SED-NET-002. Fixture:
`spawn_packets.json`.

**SED-NET-002** (`source_suggested_black_box_confirmed`, client agreement, confidence high). The entry 8
of a display starts a transition each time that it arrives, also with a value equal to the current
value. A server that starts a transition must send the entry 8 in the same packet as the changed
entries. A server that starts no transition must not send the entry 8. Fixture:
`interpolation.json`.

**SED-NET-003** (`source_suggested_black_box_confirmed`, wire, confidence high). When the position and
an entry change in the same tick, the move packet comes before `set_entity_data` (TRK-UPD-002).

## 4. The entries of all entities

TRK-DATA-002 states the entries 0 to 7, their serializers and their defaults. This section states
their effect for the still kinds.

**SED-BAS-001** (`source_suggested_black_box_confirmed`, client agreement, confidence high). These base
entries have an effect for a still kind:

| Index | Meaning | Effect |
|-------|---------|--------|
| 0, bit `0x20` | invisible | SED-BAS-002 |
| 0, bit `0x40` | glowing | the client draws an outline around the entity |
| 2 | custom name | the text of the name tag |
| 3 | custom name visible | SED-BAS-003 |
| 5 | no gravity | none on the client (SED-TRK-003) |

The entries 1, 4, 6 and 7 can keep their defaults. Fixture: `row_right.png`.

**SED-BAS-002** (`source_suggested_black_box_confirmed`, client agreement, confidence high). The bit "invisible" has a
different effect for each kind:

- An item frame shows no frame, but it shows its item.
- An armor stand shows no body. A viewer in spectator mode sees a translucent body.
- A block display does not change.

Fixtures: `row_right.png`, `row_left.png`, `names.png` (an invisible armor stand is between the second
item frame and the last armor stand).

**SED-BAS-003** (`black_box_confirmed`, client agreement, confidence high). The client shows a name tag
when the entry 3 is true and the entry 2 has a text. This applies to an armor stand, a block display,
an interaction and a pig. The client shows no name tag of a pig while the player hides the interface.
An item frame does not show the name of these entries (SED-FRM-005). Fixtures: `row_left.png`,
`row_right.png`, `names.png`.

## 5. The displays

### 5.1 Entries

**SED-DSP-001** (`source_suggested_black_box_confirmed`, wire, confidence high). Each display has the
entries 0 to 7 (TRK-DATA-002) and these entries. Fixture: `types.json`.

| Index | Meaning | Serializer | Default |
|-------|---------|------------|---------|
| 8 | start of the transition, in client ticks from the arrival | 1, VarInt | 0 |
| 9 | duration of the transition, in client ticks | 1, VarInt | 0 |
| 10 | duration of a teleport, in client ticks | 1, VarInt | 0 |
| 11 | translation, in blocks | 39, three f32 values x, y, z | `(0, 0, 0)` |
| 12 | scale | 39, three f32 values x, y, z | `(1, 1, 1)` |
| 13 | left rotation | 40, a quaternion of four f32 values x, y, z, w | `(0, 0, 0, 1)` |
| 14 | right rotation | 40, a quaternion of four f32 values x, y, z, w | `(0, 0, 0, 1)` |
| 15 | billboard (SED-DSP-007) | 0, byte | 0 |
| 16 | brightness (SED-DSP-008) | 1, VarInt | −1 |
| 17 | view range (SED-DSP-009) | 3, f32 | 1.0 |
| 18 | shadow radius, in blocks; 0 draws no shadow | 3, f32 | 0.0 |
| 19 | shadow strength, 0 to 1 | 3, f32 | 1.0 |
| 20 | width of the culling box (SED-DSP-010) | 3, f32 | 0.0 |
| 21 | height of the culling box (SED-DSP-010) | 3, f32 | 0.0 |
| 22 | colour of the outline, `0xRRGGBB`; −1 gives the default colour (SED-BAS-001) | 1, VarInt | −1 |

**SED-DSP-002** (`source_suggested_black_box_confirmed`, wire, confidence high). Each display type has
these other entries. Fixture: `types.json`.

| Type | Index | Meaning | Serializer | Default |
|------|-------|---------|------------|---------|
| `block_display` | 23 | the block state to draw | 14, block state | `air` (0) |
| `item_display` | 23 | the item stack to draw | 7, item stack | empty |
| `item_display` | 24 | the item display context (SED-DSP-011) | 0, byte | 0 |
| `text_display` | 23 | the text | 5, text component | an empty text |
| `text_display` | 24 | the maximum width of a line, in pixels of the font | 1, VarInt | 200 |
| `text_display` | 25 | the background colour, `0xAARRGGBB` | 1, VarInt | 1073741824 (`0x40000000`) |
| `text_display` | 26 | the opacity of the letters, an unsigned byte | 0, byte | −1 (255) |
| `text_display` | 27 | the text flags (SED-DSP-012) | 0, byte | 0 |

A display with only its defaults draws nothing. Fixture: `defaults.png`.

### 5.2 Transition

**SED-DSP-003** (`source_suggested_black_box_confirmed`, client agreement, confidence high). Let `D` be
the entry 9, and `S` the entry 8. Let a `set_entity_data` with the entry 8 and with changed entries
arrive between two client ticks. Let tick 0 be the next client tick. The progress of the
transition at tick `k` is `(k − S) / D`, clamped to 0 to 1. At the progress `p`, each shown value
of the table is the interpolation from the old shown value to the new value.

| Entry | Interpolation |
|-------|---------------|
| 11, 12, 18, 19 | linear |
| 13, 14 | the shorter arc between the two quaternions, at a constant speed |
| 26 | linear, for values from 0 to 127 |
| 25 | linear for each of the four channels |

Between two client ticks, the progress uses the partial tick (CENTS-TIME-001). The other entries,
for example the block state, the text and the brightness, change at once at tick 0. A change
from or to an opacity above 127 has an unspecified path. Fixture: `interpolation.json`.

**SED-DSP-004** (`source_suggested_black_box_confirmed`, client agreement, confidence high). These cases
follow. Fixture: `interpolation.json`.

- When `D` is 0 or less, the new values show at once.
- When `S` is more than 0, the old values stay until tick `S`. The transition then has its full
  duration.
- When `S` is less than 0, the transition starts with the progress `−S / D`.
- A change without the entry 8 does not restart the time. When the last start is more than `D`
  client ticks old, the new values show at once.
- A new start during a transition uses the shown value of that time as the old value. The new
  transition has its full duration.
- The entry 8 with no changed value restarts the last transition from its old value. The display
  jumps back.
- A change of the entry 9 alone during a transition keeps the start and the old value. The progress
  uses the new duration.

**SED-DSP-005** (`source_suggested_black_box_confirmed`, client agreement, confidence high). The first
values that a client receives for a display show with no transition, also when the entries 8 and 9 are
present. A display draws nothing before its first client tick. Thus a viewer that pairs late sees
the last values at once. A server that shows a transition after the spawn must send the new values at
least one tick after the spawn bundle. Fixture: `interpolation.json`.

### 5.3 Position and rotation

**SED-DSP-006** (`source_suggested_black_box_confirmed`, client agreement, confidence high). The position
is the origin of the transformation. The yaw and the pitch turn the display before the client
applies the transformation. A position packet or a rotation packet moves a display in this way:

1. When the entry 10 is 0, the new position, yaw and pitch show at once.
2. When the entry 10 is `T`, more than 0, the display goes to the new position, yaw and pitch in `T`
   client ticks. The change in each client tick is equal. The yaw takes the shorter arc.
3. A new target during this time replaces the old target. The display goes from its current position
   to the new target in `T` client ticks.
4. With `T` more than 0, a packet with a target equal to the current target changes nothing.
5. A packet that arrives while the entry 10 is 0 also ends an active movement. The display stays at the
   new position. A packet beyond the snap distance does not end the movement. CENTS-INTERP-006 gives an
   example of each case.

No fixture shows item 5. Its label is `source_suggested`, with the confidence medium, and its experiment
is CENTS-E8.

A yaw and a pitch have a step of 1/256 turn on the wire (TRK-WIRE-004). A display that needs an exact
rotation must use the left rotation instead.

This is the linear form of CENTS-INTERP-006, with `T` as its length. This
movement and a transition do not depend on each other. Fixtures: `teleport.json`,
`teleport_duration.json`, `spawned.json`.

**SED-DSP-013** (`source_suggested_black_box_confirmed`, client agreement, confidence high). A change of the entry 10
applies to the next position packet. It does not change a movement that is active. When the entry 10
and the position change in the same tick, the move packet comes first (SED-NET-003) and uses the
old duration. A server that needs the new duration must send the entry 10 in an earlier tick.
Fixture: `teleport_duration.json`.

### 5.4 Looks

**SED-DSP-007** (`source_suggested_black_box_confirmed`, client agreement, confidence high). The
billboard selects the rotation of the display. Fixtures: `billboard.png`, `billboard_side.png`,
`spawn_packets.json`.

| Value | Saved name | Yaw | Pitch |
|-------|------------|-----|-------|
| 0 | `fixed` | of the entity | of the entity |
| 1 | `vertical` | of the camera | of the entity |
| 2 | `horizontal` | of the entity | of the camera |
| 3 | `center` | of the camera | of the camera |

An angle "of the camera" turns the front of the display against the direction of the view. With the
value 3, the display is thus parallel to the screen, wherever the camera is.

**SED-DSP-008** (`source_suggested_black_box_confirmed`, client agreement, confidence high). The
brightness is −1, or `block << 4 | sky << 20` with a block light and a sky light from 0 to 15. With −1,
the display has the light of the world at its position. Each other value replaces that light.
Fixtures: `spawn_packets.json` (block 7 and sky 15 give 15728752), `block_looks.png`.

**SED-DSP-009** (`source_suggested_black_box_confirmed`, client agreement, confidence high). The client draws a display
when the distance from the camera to its position is less than `64 · v · o` blocks. `v` is the
entry 17. `o` is the client option for the distance of entities, 1 by default. The server does not
send a display outside the tracking range (SED-TRK-001), whatever the value of `v`. Fixtures:
`view_range.png` (displays at 62 and 66 blocks), `view_range_half.png` (displays at 30 and 34 blocks),
`block_looks.png`.

**SED-DSP-010** (`source_suggested_black_box_confirmed`, client agreement, confidence high). The culling
box has the width of the entry 20 on X and Z, and the height of the entry 21. Its bottom centre is at
the position. The client does not draw the display when the box is outside the view. When the width or
the height is 0, the client always draws the display in the view range. The transformation does
not change the box. A server that sets the box must make it large enough for the full transformation.
Fixtures: `culling.png`, `culling_in_view.png`.

**SED-DSP-011** (`source_suggested_black_box_confirmed`, wire, confidence high). The item display context
selects the transform of the item model. Fixture: `spawn_packets.json`.

| Value | Saved name | Value | Saved name |
|-------|------------|-------|------------|
| 0 | `none` | 5 | `head` |
| 1 | `thirdperson_lefthand` | 6 | `gui` |
| 2 | `thirdperson_righthand` | 7 | `ground` |
| 3 | `firstperson_lefthand` | 8 | `fixed` |
| 4 | `firstperson_righthand` | 9 | `on_shelf` |

**SED-DSP-012** (`source_suggested_black_box_confirmed`, wire, confidence high). The text flags are:

| Bit | Meaning |
|-----|---------|
| `0x01` | the letters have a shadow |
| `0x02` | the text shows through blocks |
| `0x04` | the client uses its default background in place of the entry 25: black with an opacity of 25 % |
| `0x08` | the lines align to the left |
| `0x10` | the lines align to the right |

With neither `0x08` nor `0x10`, the lines are centred. With both bits, the lines align to the left.
When the player selects the text background for all texts, the default background uses the opacity of
that client option in place of 25 %. Fixtures: `spawn_packets.json`, `text.png`, `see_through.png`,
`default_background.png`, `default_background_option.png`.

**SED-DSP-014** (`source_suggested_black_box_confirmed`, client agreement, confidence high). The client
breaks a line that is wider than the entry 24. A line feed in the text also starts a new line. The
background colour 0 draws no background. The opacity acts on the letters and not on the background. At
the opacity 20, the letters are not visible. Fixture: `text.png`.

One pixel of the font is 0.025 block at the scale 1. The bottom centre of the text is at the origin
of the transformation.

## 6. The interaction

**SED-INT-001** (`source_suggested_black_box_confirmed`, wire, confidence high). CENTS-DATA-006 states the
entries 8 (width), 9 (height) and 10 (response), their defaults, and the entity box. The fixture
`types.json` confirms the serializers and the defaults. The fixture `defaults.json` confirms the
box of the client: an interaction with no entry has the box `1 × 1`, not the size `0 × 0` of the type.

**SED-INT-002** (`black_box_confirmed`, client agreement, confidence high). The client draws nothing for an
interaction, with the exception of its name tag (SED-BAS-003). Fixture: `row_right.png`.

**SED-INT-003** (`source_suggested_black_box_confirmed`, client agreement, confidence high). When the entry 10 is true,
the arm of the player swings for a use of the interaction. When it is false, the arm does not swing for
a use. The arm swings for an attack with each value of the entry. The client sends the packet of the use
and of the attack for each value of the entry. Fixture: `use.json`.

## 7. The item frames and the painting

### 7.1 The item frames

**SED-FRM-001** (`source_suggested_black_box_confirmed`, wire, confidence high). An item frame has the
entries 0 to 7 (TRK-DATA-002) and these entries. The two item frame types have the same entries.

| Index | Meaning | Serializer | Default |
|-------|---------|------------|---------|
| 8 | the front | 12, direction | south (3) |
| 9 | the item stack to show | 7, item stack | empty |
| 10 | the rotation of the item, 0 to 7, in steps of 45° | 1, VarInt | 0 |

The ids of a direction are: down 0, up 1, north 2, south 3, west 4, east 5. Fixtures: `types.json`,
`frames_south_east.png`, `frames_north_west_down.png`.

**SED-FRM-002** (`source_suggested_black_box_confirmed`, client agreement, confidence high). The client
takes the frame cell from the position of a packet: each coordinate of the cell is the floor of the
coordinate. It takes the front from the field "data" of `add_entity`, then from each entry 8 that
arrives. The yaw and the pitch follow from the front:

| Front | Yaw | Pitch |
|-------|-----|-------|
| down | 0 | 90 |
| up | 0 | −90 |
| north | 180 | 0 |
| south | 0 | 0 |
| west | 90 | 0 |
| east | −90 | 0 |

The client ignores the yaw and the pitch of `add_entity`. A server must send the front in the
field "data". When the front is not south, it must also send the entry 8 in the spawn bundle. An entry 8
that disagrees with the field "data" wins. Fixtures: `add_and_data.json`, `spawn_packets.json`.

**SED-FRM-003** (`source_suggested_black_box_confirmed`, client agreement, confidence high). Let `c` be the
centre of the frame cell, and `d` the unit vector of the front. On the client, the position of an item
frame is `c − 0.46875 · d`. The entity box has that position as its centre. Its size is 0.0625 along
the front and 0.75 on the two other axes. When the item stack has the component `minecraft:map_id`, the
size on the two other axes is 1. The box is thus against the support block. At each time, the current
frame cell, front and item stack give the box. Fixtures: `spawned.json`, `add_and_data.json`.

**SED-FRM-004** (`black_box_confirmed`, wire, confidence high). A change of the front sends the entry 8. A
change of the frame cell sends a position packet with the frame cell as the position. The client shows
each change at once (CENTS-INTERP-005). Fixtures: `spawn_packets.json`, `spawned.json`.

**SED-FRM-005** (`source_suggested_black_box_confirmed`, client agreement, confidence high). These looks belong to an item
frame:

- An item with the component `minecraft:map_id` shows its map. The map turns clockwise
  by 90° for each step of the entry 10, so the values 0 and 4 look the same.
- A glow item frame shows its item at full light, also in the dark. Its frame is brighter than the
  frame of an item frame in the dark.
- The client shows the custom name of the item stack when the crosshair of the player points at the
  item frame.

Fixtures: `frame_map.png`, `frames_night.png`, `crosshair_name.png`.

### 7.2 The painting

**SED-PNT-001** (`source_suggested_black_box_confirmed` for the type data, the indices and the serializers;
`source_suggested` for the defaults and the value forms; wire, confidence medium). The type `minecraft:painting` has the
range of 10 chunks, no periodic update and no velocity packet. The size of the type is `0.5 × 0.5`,
and it is not the entity box (SED-PNT-003). A painting has the entries 0 to 7 (TRK-DATA-002) and these
entries. The type artefact of `entity-tracking.md` confirms the indices and the serializers.

| Index | Meaning | Serializer | Default |
|-------|---------|------------|---------|
| 8 | the front: the direction in which the picture points | 12, direction | south (3) |
| 9 | the painting variant | 34, painting variant | the entry with the id 0 of the registry `minecraft:painting_variant` |

The value of the entry 9 has one of two forms:

- A VarInt that is more than 0: the id of an entry of the registry `minecraft:painting_variant`, plus 1.
  The id is the position in the registry data that the server sent, from 0.
- The VarInt 0, then the variant itself. Its fields are, in this order: the width as a VarInt, the height
  as a VarInt, the texture as an identifier, the optional title and the optional author. Each optional
  field is a Boolean, and a text component when the Boolean is true.

**SED-PNT-002** (`source_suggested`, client agreement, confidence medium). The position of `add_entity`
and of each position packet gives the cell of the painting: each coordinate of the cell is the floor of
the coordinate. The server must send the cell in these packets, not the centre of the box of SED-PNT-003.
That centre can be in another cell.

The client takes the front from the field "data" of `add_entity`, then from each entry 8
that arrives. The ids of the directions are those of SED-FRM-001. The front is north, south, west or
east. The server must not send another front. The yaw is that of SED-FRM-002, and the pitch is 0.
When the front is not south, the spawn bundle must have the entry 8. The client shows a change of the
cell, of the front or of the variant at once (CENTS-INTERP-005).

**SED-PNT-003** (`source_suggested`, client agreement, confidence medium). The current cell, front and
variant give the entity box of a painting. The width `w` and the height `h` are the fields `width` and
`height` of the variant (REG-FLD-117), in blocks. Let `c` be the centre of the cell and `d` the unit
vector of the front. Let `l` be the unit vector of this table:

| Front | `d` | `l` |
|-------|-----|-----|
| north | `(0, 0, −1)` | `(−1, 0, 0)`, west |
| south | `(0, 0, 1)` | `(1, 0, 0)`, east |
| west | `(−1, 0, 0)` | `(0, 0, 1)`, south |
| east | `(1, 0, 0)` | `(0, 0, −1)`, north |

1. Let `o(n)` be 0.5 when `n` is even, and 0 when `n` is odd.
2. The centre of the box is `c − 0.46875 · d + o(w) · l + o(h) · (0, 1, 0)`.
3. The size of the box is 0.0625 along the front, `w` along `l` and `h` on y.
4. The position of the painting on the client is the centre of the box.

- **Example:** the cell is `(0, 64, 0)`, the front is south, and the variant is 4 blocks wide and 2 blocks
  high. The centre is `(1, 65, 0.03125)`. The box goes from `(−1, 64, 0)` to `(3, 66, 0.0625)`.
- **Example:** the cell is `(0, 64, 0)`, the front is west, and the variant is 1 block wide and 1 block
  high. The centre is `(0.96875, 64.5, 0.5)`. The box goes from `(0.9375, 64, 0)` to `(1, 65, 1)`.

Experiment for SED-PNT-001 to SED-PNT-003: SED-E11.

## 8. The armor stand

**SED-ARM-001** (`source_suggested_black_box_confirmed`, wire, confidence high). An armor stand has the
entries 0 to 14 of a living entity (TRK-DATA-002) and these entries. An armor stand is not a mob.
Fixture: `types.json`.

| Index | Meaning | Serializer | Default in degrees |
|-------|---------|------------|--------------------|
| 15 | flags (SED-ARM-002) | 0, byte | 0 |
| 16 | head rotation | 9, three f32 values x, y, z | `(0, 0, 0)` |
| 17 | body rotation | 9 | `(0, 0, 0)` |
| 18 | left arm rotation | 9 | `(−10, 0, −10)` |
| 19 | right arm rotation | 9 | `(−15, 0, 10)` |
| 20 | left leg rotation | 9 | `(−1, 0, −1)` |
| 21 | right leg rotation | 9 | `(1, 0, 1)` |

**SED-ARM-002** (`source_suggested_black_box_confirmed`, wire, confidence high). The flags are:

| Bit | Meaning |
|-----|---------|
| `0x01` | small (CENTS-DATA-005) |
| `0x04` | the arms show |
| `0x08` | the base plate does not show |
| `0x10` | marker (CENTS-DATA-005) |

The bit `0x02` has no meaning. With the flags 0, the base plate shows and the arms do not show.
Fixtures: `spawn_packets.json` (`ShowArms` and `NoBasePlate` give 12, and `Small` makes it 13),
`row_left.png`. CENTS-E14 gives the value of the marker flag.

**SED-ARM-003** (`black_box_confirmed`, client agreement, confidence high). An armor stand needs no health
entry and no attribute packet at the spawn (SED-SPN-004). A change of its yaw sends the rotation packet
and `rotate_head` (TRK-UPD-008). The equipment of an armor stand goes in `set_equipment`
(TRK-SPN-001, item 4), not in the entity data. Fixtures: `add_and_data.json`, `spawn_packets.json`.

**SED-ARM-004** (`source_suggested`, client agreement, confidence medium). The small flag changes the
model of an armor stand. The head of a small armor stand is larger, relative to the body, than the head
of an adult one. The table gives the factors. A factor applies about the origin of the entity, at the
feet, except where the table gives another point. One pixel is 1/16 block.

| Part of a small armor stand | Factor |
|-----------------------------|--------|
| the body, the arms, the legs, the two body sticks, the shoulder stick and the base plate | 0.5 on each axis |
| the armor on the body, the legs and the feet, and the items in the two hands | 0.5 on each axis |
| the head stick | 0.5 on x and z, and 0.75 on y, about the pivot of the head |
| a helmet, and each other item in the head slot | 0.75 on each axis, about the pivot of the head |
| the pivot of the head | 11.25 pixels above the feet |

- The pivot of the head is the point about which the entry 16 turns the head. For an adult armor stand,
  it is 23 pixels above the feet. Half of that value is 11.5 pixels, which is not the value of this rule.
- The head stick is `2 × 7 × 2` pixels for an adult, and `1 × 5.25 × 1` pixels for a small armor stand.
- The texture coordinates do not change.
- The attribute `minecraft:scale` multiplies all lengths of this rule.

The box and the eye height are those of CENTS-DATA-005. The factor 0.5 is the base scale of
CENT-SCR-004. The head does not get this base scale. Experiment: SED-E10.

## 9. Intentional deviations and experiments

### 9.1 Intentional deviations

**D1.**

- **Rule**: SED-NET-001 and SED-NET-002.
- **Reference**: after a `summon`, the first update sends each entry of the spawn bundle a second time.
  A display then also gets the entry 8 with the value 0. A command that changes one saved value of a
  display sends the entry 8 again, although its value is equal. The item stack is sent again in the same way.
- **Reason**: the server marks an entry as changed when it reads the saved value. A second copy of an
  equal value has no meaning for a player. A second entry 8 can restart a transition.
- **Visible to the client**: no for the second copy after the spawn. Yes for the entry 8: a transition
  can start that no person asked for.
- **Bug reference**: none.
- **Test**: a differential test ignores the first `set_entity_data` after a spawn bundle when it only
  repeats values. It ignores an entry 8 with the value 0 in a packet for a changed saved value.

**D2.**

- **Rule**: SED-SPN-005.
- **Reference**: the spawn bundle of an armor stand and of a mob always has the health entry, because
  each living entity has a health.
- **Reason**: a server can place such an entity with no health. The client shows the same result.
- **Visible to the client**: no.
- **Bug reference**: none.
- **Test**: a differential test of a vanilla armor stand compares the entry. It does not compare an
  entity that has no health on the server.

**D3.**

- **Rule**: SED-SPN-003.
- **Reference**: the spawn bundle never has an entry with its default value.
- **Reason**: the server can keep an entry after the entry returns to its default. It then sends that
  entry in the spawn bundle.
- **Visible to the client**: no. The value is equal to the default that the client uses.
- **Bug reference**: none.
- **Test**: a differential test removes the entries with a default value from the two bundles.

**D4.**

- **Rule**: SED-FRM-002.
- **Reference**: the field "data" of `add_entity` for a frame has the current front.
- **Reason**: the server keeps the field "data" of the spawn. A viewer that arrives after a change
  of the front gets the front of the spawn in that field.
- **Visible to the client**: no. The spawn bundle has the entry 8, and the entry wins.
- **Bug reference**: none.
- **Test**: a differential test of a frame with a changed front compares the entry 8. It does not
  compare the field "data".

### 9.2 Experiments

`tools/vanilla-oracle/README.md`, section "Client frames", states how to run the scenes of
`tools/scenes-still-entities/`.

**SED-E1** (scene `still_defaults`). Give the client an `add_entity` for each still kind and for a pig, and
no other packet. Write the type data, the entries with their defaults, and the state of each entity.
Result: `types.json`, `defaults.json` and `defaults.png`. The displays and the interaction draw nothing.
The item frames, the armor stand and the pig show, and the two living entities have their maximum health.

**SED-E2** (scene `still_add_and_data`).

1. Give the client an `add_entity` and a `set_entity_data` for each still kind and for a pig. Put
   some of them in the air. Do not send health.
2. For an armor stand and a pig, use a head yaw that differs from the yaw.
3. For the item frames, use the six fronts. Use a yaw and a pitch that disagree with the front.
4. Give one item frame an entry 8 that disagrees with the field "data".
5. Write the state after 2 ticks and after 132 ticks.

Result: `add_and_data.json` and four frames. No entity moves, falls, dies or ends.

**SED-E3** (scene `still_interpolation`). Give the client displays with the duration 10. Change the
transformation with the entry 8 at 0, 4 and −4, and without it. Change the target in the middle of a
transition. Send the entry 8 alone, and the entry 9 alone. Write the shown values in each client
tick. Result: `interpolation.json`.

**SED-E4** (scene `still_spawn`). Summon each still kind with its defaults and with each saved value.
Then change one value at a time, move the entities and turn them. Move a display with a
teleport duration of 10 to a new target in the middle of a movement. Result: `spawn_packets.json`,
`spawned.json` and `teleport.json`.

**SED-E5** (scene `still_looks`). Show these displays, then capture a frame of each group. Result: six frames.

- text displays that differ in one entry;
- block displays with a brightness, a view range and a shadow;
- a display behind the camera, with and without a culling box;
- the four billboards from two sides.

**SED-E6** (scene `still_player_view`). Put the player in creative mode and show the interface.

1. Summon a display with the teleport duration 10. Move it a few ticks before a periodic move of the
   server (TRK-UPD-003). The periodic move has a target equal to the current target.
2. Move the display again. After 4 ticks, change the teleport duration to 20.
3. Show a pig, an item frame and an armor stand with a name, and an invisible armor stand.
4. Point the crosshair at an item frame whose item has a name.
5. Show a text behind blocks with the bit `0x02` and one without it. Show a text with the bit `0x04`
   and a red background.
6. Show two displays at 62 and 66 blocks. Show the two item frame types at night.

Result: `teleport_duration.json` and six frames. Each movement of the display ends 10 ticks after its
start.

**SED-E7** (scene `still_half_distance`). Set the client option for the distance of entities to 0.5. Show
two displays at 30 and 34 blocks. Result: `view_range_half.png`. Only the first display shows.

**SED-E8** (scene `still_use`). In creative mode, use and attack an interaction with the entry 10 false,
then one with the value true. After each pair, the scene marks the use and the attack that the server
received with one display each. Then show item frames with a map and the entry 10 at 0, 1, 2 and 4.
Result: `use.json` and `frame_map.png`.

**SED-E9** (scene `still_text_option`). Set the client options so that all texts have a background with the
opacity 100 %. Show a text with the bit `0x04` and a red background, and one without the bit. Result:
`default_background_option.png`. The first background is opaque black, and the second one is red.

**SED-E10.** Put an adult armor stand and a small one side by side, with arms. Take a frame from the front
with no equipment, and a frame with a helmet, a chestplate and a sword. Measure the head stick, the
pivot of the head and the helmet in the two frames. Expected result: the lengths of SED-ARM-004.

**SED-E11.** Summon a painting for each of the four fronts and each of these variants: `minecraft:kebab`
(`1 × 1`), `minecraft:pool` (`2 × 1`), `minecraft:wanderer` (`1 × 2`), `minecraft:fighters` (`4 × 2`),
`minecraft:skeleton` (`4 × 3`). Record the packets of the server, and the position and the box of each
painting on the client. Then change the variant and the front of one painting, and record them again.
Expected result: the values of SED-PNT-001 to SED-PNT-003.

## 10. Unresolved

This section has no items.
