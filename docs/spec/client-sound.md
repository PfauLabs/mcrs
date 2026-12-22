# Client sound subsystem: behavioural specification

Version: see `assets/minecraft/version.json`.

This document states how the vanilla client loads sound event definitions from resource packs,
resolves sound entries, scales category volumes, handles clientbound sound packets, computes
spatial attenuation, manages playback channels, and triggers local sounds. The server broadcast
rules, wire coordinate encoding, and block sound formulas are in
[server-sounds.md](server-sounds.md). This document does not prescribe an architecture.

## 0. Conventions

### 0.1 Terms

- **Client**, **server**, **vanilla client**, **vanilla server**, **clientbound**: as
  `login.md`, section 0.1, defines them.
- **Client tick**: one simulation tick of the client (20 ticks per second).
- **Sound event**: a named entry identified by a resource location (for example,
  `minecraft:block.stone.place`) that maps to a weighted list of playable sounds and an optional
  subtitle translation key.
- **Sound entry**: one element inside the `sounds` array of a sound event registration in
  `sounds.json`. It refers either to a sound file (`type: "file"`) or to another sound event
  (`type: "event"`).
- **Sound category**: one of the 11 named mixer channels (`master`, `music`, `record`, `weather`,
  `block`, `hostile`, `neutral`, `player`, `ambient`, `voice`, `ui`) assigned integer values `0`
  through `10`.
- **Sound instance**: one scheduled or active playback request with a sound event identifier, a
  sound category, requested volume and pitch, a world position, a loop flag, a delay, an
  attenuation mode, a relative flag, and a random source.
- **Channel**: one playback slot in the audio backend, acquired from either the static pool or the
  streaming pool.
- **Listener**: the audio observer pose (position, forward vector, and up vector) that tracks the
  active camera.
- **Fixed range**: an optional float field on a sound event value (`range`). The server uses it for
  broadcast distance; the client uses entry attenuation distance (CSND-ATT-002).
- **Runtime category gain** (`g(c)`): a transient per-category multiplier in `[0.0, 1.0]` (default
  `1.0`), separate from the saved option slider, clamped to `[0.0, 1.0]` when updated.
- **Silent start**: a per-instance option that lets a sound allocate a channel while its effective
  gain is `0.0`, so that the sound can become audible if its gain increases later.
- **Subtitle**: an optional translation key string attached to a sound event registration for
  closed-caption display.
- **Block sound set**: the data-pack record attached to a block state containing base `volume`, base
  `pitch`, and optional sound events `break_sound`, `step_sound`, `place_sound`, `hit_sound`, and
  `fall_sound`.

### 0.2 Provenance, kind and observer

The labels of [registry.md](registry.md), section 0.3, apply. The rule kinds are those of
[README.md](README.md), section "Semantics, not accidents".

The observer of each rule is a player in normal play who hears audio or sees subtitles, or the
vanilla client that decodes packets and reads resource packs.

Every rule derived from the reference carries `source_suggested` until a black-box experiment
against the vanilla game confirms it. `docs/spec/fixtures/display-packets/sound.json` holds bodies
of `sound`, `sound_entity` and `stop_sound` that a vanilla server sent. They confirm the layouts of
CSND-NET-001 to CSND-NET-004. `client-reactions.json` in the same directory holds the reactions of
the vanilla client to a category that is not in the table of CSND-CAT-001. The other experiments in
section 8 have not run yet.

### 0.3 ID prefixes

| Prefix | Subject |
|--------|---------|
| `CSND-JSON` | `sounds.json` schema, stacking, and resource validation |
| `CSND-RES` | recursive `type: "event"` resolution and weighted selection |
| `CSND-CAT` | sound categories, volume scaling, pitch clamping, and muting |
| `CSND-NET` | clientbound `sound`, `sound_entity`, and `stop_sound` handling |
| `CSND-ATT` | attenuation modes, effective distance, listener pose, and delay |
| `CSND-CHN` | channel pools, lifetimes, looping, pause, disconnect, and stop |
| `CSND-LOC` | local client-caused sounds |
| `CSND-EXP` | planned experiments against the vanilla game |

### 0.4 Scope

In scope:

- parsing and stacking `assets/<namespace>/sounds.json` across resource packs;
- resolving sound event entries and selecting sound variants;
- category sliders, volume scaling, pitch clamping, and zero-volume skipping;
- decoding and acting on `sound`, `sound_entity`, and `stop_sound`;
- spatial attenuation, listener pose updates, and distance delay;
- static and streaming channel pools, pause, disconnect, and stop filtering;
- local UI, block break, block hit, item pickup, and experience orb pickup sounds.

Out of scope:

- server broadcast filtering and coordinate encoding ([server-sounds.md](server-sounds.md));
- audio codec decoding internals (Vorbis framing) and OS audio device drivers;
- music selection timers, biome ambient loops, and mob-specific tickable sounds;
- subtitle HUD layout and underwater air-bubble pop sounds.

### 0.5 Constants

| Value | Data | Rule |
|-------|------|------|
| Default `volume`, `pitch`, `weight` in `sounds.json` | `1.0`, `1.0`, `1` | CSND-JSON-003 |
| Default `attenuation_distance` in `sounds.json` | `16` | CSND-JSON-003 |
| Default `stream`, `preload`, `replace` | `false` | CSND-JSON-002, CSND-JSON-003 |
| Pitch clamp range | `[0.5, 2.0]` | CSND-CAT-003 |
| Instance volume clamp range before category scaling | `[0.0, 1.0]` | CSND-CAT-002 |
| Fixed-point wire coordinate divisor | `8.0` | CSND-NET-002 |
| Distance delay threshold (squared) | `100.0` (10 blocks) | CSND-ATT-004 |
| Distance delay speed | `40.0` blocks per second | CSND-ATT-004 |
| Default total channel count (when unreported) | `30` (`25` static + `5` streaming) | CSND-CHN-001 |
| Streaming pool bounds | `[2, 8]` | CSND-CHN-001 |
| Static pool bounds | `[8, 255]` | CSND-CHN-001 |
| Minimum tracked source lifetime | `20` client ticks | CSND-CHN-003 |
| Queued streaming buffers per channel | `4` (1 second each) | CSND-CHN-006 |
| Looping subtitle notification interval | `10` client ticks | Unresolved |

---

## 1. Resource pack `sounds.json` schema and stacking

### CSND-JSON-001: File location and top-level map

**Observer**: a resource pack author.

**Inputs**: active resource packs ordered from lowest priority to highest priority.

**Behavior**: For each namespace, the client reads every `assets/<namespace>/sounds.json` across the
resource pack stack in ascending priority order. Each file is a JSON object whose keys are sound
event paths mapped to registration objects. The full sound event identifier is
`<namespace>:<key>`. If one file fails to parse, the client logs a warning and skips that file.

**Postconditions**: Valid registrations from each file feed into the sound event registry in pack
priority order.

Provenance: source_suggested. Kind: semantic. Confidence: medium. Experiment: CSND-EXP-001.

### CSND-JSON-002: Registration fields and `replace` stacking

**Observer**: a resource pack author.

**Inputs**: a registration JSON object for a sound event identifier.

**Behavior**: A registration object accepts these optional fields:

- `replace`: boolean, default `false`.
- `subtitle`: string translation key, default absent (`null`).
- `sounds`: array of sound entries, default empty array.

When no prior registration exists for the identifier, or when `replace` is `true`, the client
creates a new weighted entry list with the new `subtitle` and discards any previous entries. When
a prior registration exists and `replace` is `false`, the client keeps the existing `subtitle` and
appends the new entries to the existing list.

**Postconditions**: Each sound event maps to one merged entry list and one optional subtitle key.

Provenance: source_suggested. Kind: semantic. Confidence: medium. Experiment: CSND-EXP-001.

### CSND-JSON-003: Sound entry shorthand and object fields

**Observer**: a resource pack author.

**Inputs**: one element of the `sounds` array.

**Behavior**: An element is either a string or a JSON object.

- A string element is shorthand for a `type: "file"` entry with `name` equal to the string,
  `volume: 1.0`, `pitch: 1.0`, `weight: 1`, `stream: false`, `preload: false`, and
  `attenuation_distance: 16`.
- An object element accepts these fields:
  - `name`: required resource identifier string.
  - `type`: string, either `"file"` (default) or `"event"`. Any other value rejects the file.
  - `volume`: float, default `1.0`. The value must satisfy `volume > 0.0`.
  - `pitch`: float, default `1.0`. The value must satisfy `pitch > 0.0`.
  - `weight`: integer, default `1`. The value must satisfy `weight > 0`.
  - `stream`: boolean, default `false`.
  - `preload`: boolean, default `false`.
  - `attenuation_distance`: integer, default `16`.

**Postconditions**: Invalid `type`, non-positive `volume`, non-positive `pitch`, or non-positive
`weight` causes deserialization failure for the containing `sounds.json` file.

Provenance: source_suggested. Kind: semantic. Confidence: medium. Experiment: CSND-EXP-001.

### CSND-JSON-004: File path mapping and missing asset handling

**Observer**: a resource pack author or player.

**Inputs**: a `type: "file"` sound entry with identifier `<ns>:<path>`.

**Behavior**: The client resolves the audio file path to `assets/<ns>/sounds/<path>.ogg`. If that
resource does not exist in the active pack stack, the client logs a warning and omits the entry
from the sound event list.

**Postconditions**: Every registered `type: "file"` entry points to an existing `.ogg` resource.

Provenance: source_suggested. Kind: semantic. Confidence: medium. Experiment: CSND-EXP-001.

---

## 2. Recursive event resolution and variant selection

### CSND-RES-001: Recursive `type: "event"` entry resolution

**Observer**: a resource pack author or player.

**Inputs**: a `type: "event"` entry referencing target identifier `T`, with outer values
`(volume_o, pitch_o, weight_o, stream_o)`.

**Behavior**: A `type: "event"` entry delegates to the sound event registered under `T` in the merged
sound event registry:

- Its selection weight equals the current total weight of `T`, or `0` if `T` is not registered. It
  does not use `weight_o` for selection.
- When selected, it recursively picks a sound from `T`. If `T` is absent or yields nothing, the
  resolution yields nothing.
- Otherwise, it returns a resolved sound with the target file location, `volume = volume_t *
  volume_o`, `pitch = pitch_t * pitch_o`, `stream = stream_t || stream_o`, `preload = preload_t`,
  and `attenuation_distance = attenuation_distance_t`.
- Preload requests propagate recursively to `T`.

**Postconditions**: Nested `type: "event"` chains resolve to a single `type: "file"` entry with
multiplied volume and pitch and logical-OR streaming.

Provenance: source_suggested. Kind: semantic. Confidence: medium. Experiment: CSND-EXP-002.

### CSND-RES-002: Weighted random selection

**Observer**: a player or a client receiving a seeded sound packet.

**Inputs**: a registered sound event list and a random source.

**Behavior**: The client computes `total_weight` as the sum of the selection weights of all entries
in the list. If the list is empty or `total_weight` is `0`, selection returns nothing. Otherwise,
the client draws an integer `k` uniformly from `[0, total_weight)` and iterates through the entries
in registration order. For each entry, the client subtracts the entry weight from `k` and returns
the resolved sound of the first entry where `k < 0`.

**Postconditions**: Two clients with the same resource packs and the same random seed select the
same sound variant.

Provenance: source_suggested. Kind: semantic. Confidence: medium. Experiment: CSND-EXP-002.

### CSND-RES-003: Missing or empty sound event

**Observer**: a player or client log viewer.

**Inputs**: a play request for an identifier absent from the sound event registry or whose weighted
selection yields nothing.

**Behavior**: The client starts no audio channel and returns without playing audio. The client logs
one warning per missing identifier until the next resource reload.

**Postconditions**: Unknown or empty sound events do not crash the client.

Provenance: source_suggested. Kind: semantic. Confidence: medium. Experiment: CSND-EXP-002.

---

## 3. Categories, volume scaling, and pitch clamping

### CSND-CAT-001: Sound categories and wire ordinals

**Observer**: the vanilla client and a player adjusting sound sliders.

**Inputs**: a sound category value on the wire or in client options.

**Behavior**: The client defines exactly 11 sound categories in this fixed ordinal order:

| Ordinal | Name |
|---------|------|
| `0` | `master` |
| `1` | `music` |
| `2` | `record` |
| `3` | `weather` |
| `4` | `block` |
| `5` | `hostile` |
| `6` | `neutral` |
| `7` | `player` |
| `8` | `ambient` |
| `9` | `voice` |
| `10` | `ui` |

Each category option slider stores a normalized volume in `[0.0, 1.0]` with default `1.0`.

An ordinal below `0` or above `10` in `sound`, `sound_entity` or `stop_sound` is a decode error. The
client must close the connection. It must not replace the ordinal with another category, and it must
not play or stop a sound.

**Postconditions**: Every sound packet category ordinal maps uniquely to one mixer category.

Provenance: source_suggested_black_box_confirmed for an ordinal that is not in the table
(`docs/spec/fixtures/display-packets/client-reactions.json`, the cases with `category` in their
name). source_suggested for the names of the table and the sliders. Kind: wire. Confidence: high for
the first part, medium for the second part. Experiments: CSND-EXP-003, CSND-EXP-008.

### CSND-CAT-002: Effective volume calculation

**Observer**: a player listening at different slider settings.

**Inputs**: requested instance volume `v_req`, selected entry volume `v_entry`, sound category
`c`, option slider values `slider(c)` and `slider(master)`, and runtime category gain `g(c)`
(default `1.0`, clamped to `[0.0, 1.0]` on update).

**Behavior**: The client computes:

1. `v_inst = v_req * v_entry`.
2. `v_cat = slider(master)` when `c` is `master`; otherwise `slider(c) * slider(master)`.
3. `v_final = clamp(v_inst, 0.0, 1.0) * clamp(v_cat, 0.0, 1.0) * g(c)`.

Because `v_inst` is clamped to `[0.0, 1.0]` before gain multiplication, a requested volume above
`1.0` increases attenuation distance (CSND-ATT-002) without boosting peak gain above `1.0`.

**Postconditions**: The channel gain equals `v_final` in `[0.0, 1.0]`.

Provenance: source_suggested. Kind: semantic. Confidence: medium. Experiment: CSND-EXP-003.

### CSND-CAT-003: Effective pitch calculation

**Observer**: a player listening to pitch-shifted sounds.

**Inputs**: requested instance pitch `p_req` and selected entry pitch `p_entry`.

**Behavior**: The client computes `p_final = clamp(p_req * p_entry, 0.5, 2.0)` and applies `p_final`
as the channel playback pitch.

**Postconditions**: Channel pitch always lies within `[0.5, 2.0]`.

Provenance: source_suggested. Kind: semantic. Confidence: medium. Experiment: CSND-EXP-003.

### CSND-CAT-004: Zero-volume mute skip and live slider updates

**Observer**: a player muting a category or moving sliders while sounds play.

**Inputs**: a play request with `v_final == 0.0`, or a slider change for category `c`.

**Behavior**:

- When a sound starts, the client notifies registered sound listeners (such as subtitles) before
  checking `v_final == 0.0`.
- If `v_final == 0.0`, the client skips creating a channel unless the sound instance enables silent
  start or `c` is `music`.
- When the player changes the slider for category `c`, the client immediately recomputes `v_final`
  for every active channel in `c`, or for every active channel across all categories when `c` is
  `master`.

**Postconditions**: Muted non-music sounds consume no channels unless silent start is enabled, and
moving a slider updates active sound gain immediately.

Provenance: source_suggested. Kind: semantic. Confidence: medium. Experiment: CSND-EXP-003.

---

## 4. Clientbound sound packets

### CSND-NET-001: Sound event holder wire format

**Observer**: the vanilla client decoding `sound` or `sound_entity`.

**Inputs**: clientbound play packet bytes.

**Behavior**: The sound event field encodes a holder value:

- A VarInt `0` indicates an inline sound event, followed by a resource identifier string, a
  boolean `has_range`, and (when `has_range` is `true`) a big-endian `f32` value `range`.
- A non-zero VarInt `k` indicates registry entry ID `k - 1` from the `minecraft:sound_event`
  registry.

**Postconditions**: The decoder produces a sound identifier and an optional fixed range.

Provenance: source_suggested_black_box_confirmed (`docs/spec/fixtures/display-packets/sound.json`).
Kind: wire. Confidence: high.

### CSND-NET-002: Positional `sound` packet (play ID `120`)

**Observer**: the vanilla client and a player in the world.

**Inputs**: clientbound `sound` packet fields in wire order:

1. `sound`: sound event holder (CSND-NET-001).
2. `source`: VarInt category ordinal in `0..10` (CSND-CAT-001).
3. `x`, `y`, `z`: three big-endian `i32` fixed-point coordinates.
4. `volume`: big-endian `f32`.
5. `pitch`: big-endian `f32`.
6. `seed`: big-endian `i64`.

**Behavior**: The client decodes the world coordinates as `(x / 8.0f, y / 8.0f, z / 8.0f)`
(float division converted to double). The client creates a non-looping, non-relative, linear
attenuation sound instance with `volume`, `pitch`, `source`, the decoded coordinates, and a random
source seeded with `seed`. The client plays the instance immediately with no distance delay.

**Postconditions**: A positional sound plays at the decoded coordinates using the packet seed for
variant selection.

Provenance: source_suggested_black_box_confirmed for the layout
(`docs/spec/fixtures/display-packets/sound.json`), source_suggested for the reaction of the client.
Kind: wire. Confidence: medium. Experiment: CSND-EXP-004.

### CSND-NET-003: Entity-bound `sound_entity` packet (play ID `119`)

**Observer**: the vanilla client and a player in the world.

**Inputs**: clientbound `sound_entity` packet fields in wire order:

1. `sound`: sound event holder (CSND-NET-001).
2. `source`: VarInt category ordinal in `0..10` (CSND-CAT-001).
3. `entity_id`: VarInt network entity ID.
4. `volume`: big-endian `f32`.
5. `pitch`: big-endian `f32`.
6. `seed`: big-endian `i64`.

**Behavior**: The client looks up `entity_id` in the current client world. If no entity exists with
that ID, the client ignores the packet. Otherwise, the client creates a tickable, non-looping,
non-relative, linear attenuation sound instance anchored to that entity with a random source seeded
with `seed`. The sound does not start if the entity is marked silent. On each client tick, the
sound position updates to the entity's position; if the entity is removed or becomes silent, the
sound stops.

**Postconditions**: Sounds attached to moving entities track their target entity across ticks.

Provenance: source_suggested_black_box_confirmed for the layout
(`docs/spec/fixtures/display-packets/sound.json`), source_suggested for the reaction of the client.
Kind: wire. Confidence: medium. Experiment: CSND-EXP-004.

### CSND-NET-004: `stop_sound` packet (play ID `122`)

**Observer**: the vanilla client and a player hearing active sounds.

**Inputs**: clientbound `stop_sound` packet fields in wire order:

1. `flags`: 1 byte (`0x01` = has category, `0x02` = has sound identifier).
2. `source`: VarInt category ordinal, present only when `(flags & 0x01) != 0`.
3. `sound_id`: resource identifier string, present only when `(flags & 0x02) != 0`.

**Behavior**: The client stops matching active sound instances:

- Neither flag (`0x00`): stops all active sounds and clears queued and ticking sounds.
- Category only (`0x01`): stops all active sounds in `source`.
- Identifier only (`0x02`): stops all active sounds whose event identifier equals `sound_id`.
- Both flags (`0x03`): stops all active sounds in `source` whose event identifier equals
  `sound_id`.

**Postconditions**: All matching active sound channels receive a stop request.

Provenance: source_suggested_black_box_confirmed for the layout
(`docs/spec/fixtures/display-packets/sound.json`), source_suggested for the reaction of the client.
Kind: wire. Confidence: medium. Experiment: CSND-EXP-004.

---

## 5. Spatial attenuation, listener pose, and delay

### CSND-ATT-001: Attenuation modes and positioning

**Observer**: a player turning or moving relative to a sound source.

**Inputs**: sound instance `attenuation` (`linear` or `none`), `relative` flag, and world position.

**Behavior**:

- When `attenuation` is `linear`, the channel uses clamped linear distance attenuation with
  reference distance `1.0`, rolloff factor `1.0`, and maximum distance `d_max` (CSND-ATT-002).
  Gain remains unattenuated at distance `<= 1.0`, decreases linearly to `0.0` between `1.0` and
  `d_max`, and clamps to `0.0` at distance `>= d_max`.
- When `attenuation` is `none`, distance attenuation is disabled.
- When `relative` is `true`, the position is interpreted relative to the listener (head-locked,
  typically `(0, 0, 0)` for UI and music).

**Postconditions**: Positional sounds fade linearly to silence at `d_max`; non-attenuated sounds
play at uniform gain regardless of distance.

Provenance: source_suggested. Kind: semantic. Confidence: medium. Experiment: CSND-EXP-005.

### CSND-ATT-002: Effective client attenuation distance

**Observer**: a player walking away from a playing sound.

**Inputs**: selected sound entry `attenuation_distance` (default `16`) and instance volume
`v_inst` (before `[0.0, 1.0]` clamping).

**Behavior**: The client computes `d_max = max(v_inst, 1.0) * entry.attenuation_distance`. The
client uses `d_max` for linear attenuation and for non-relative subtitle range reporting. When the
sound is `relative` or uses `attenuation: none`, subtitle range is reported as positive infinity.
The client does not use the server's sound event `range` field for audio attenuation.

**Postconditions**: Audible distance scales linearly with `v_inst` above `1.0` and never drops below
`entry.attenuation_distance`.

Provenance: source_suggested. Kind: semantic. Confidence: medium. Experiment: CSND-EXP-005.

### CSND-ATT-003: Listener pose tracking

**Observer**: a player rotating the camera or moving in third-person view.

**Inputs**: the initialized active camera transform.

**Behavior**: Each update sets the audio listener position to the camera position and the listener
orientation to `(forward_vector, up_vector)`.

**Postconditions**: Stereo panning and directional audio follow the active camera, not the entity
feet position.

Provenance: source_suggested. Kind: semantic. Confidence: medium. Experiment: CSND-EXP-005.

### CSND-ATT-004: Distance delay for distant local sounds

**Observer**: a player hearing delayed local sounds such as thunder or distant events.

**Inputs**: a local sound played with `distance_delay == true`, sound position, and camera
position.

**Behavior**: If the squared distance `d^2` from the camera to the sound exceeds `100.0` (distance
greater than `10.0` blocks), the client schedules the sound with a delay of
`floor((sqrt(d^2) / 40.0) * 20.0)` client ticks. If `distance_delay` is `false` (including all
`sound` packets under CSND-NET-002), the sound plays immediately.

**Postconditions**: Distant local sounds requesting distance delay arrive at `40.0` blocks per
second.

Provenance: source_suggested. Kind: semantic. Confidence: medium. Experiment: CSND-EXP-005.

---

## 6. Channel pools, lifecycle, pause, and disconnect

### CSND-CHN-001: Static and streaming channel pools

**Observer**: a player in a dense area with many simultaneous sounds.

**Inputs**: total audio source count `N` reported by the audio backend (default `30` when
unreported) and the selected entry's `stream` flag.

**Behavior**: The client splits channels into two pools:

- Streaming pool capacity: `S = clamp(floor(sqrt(N)), 2, 8)` (default `5` when `N = 30`).
- Static pool capacity: `C = clamp(N - S, 8, 255)` (default `25` when `N = 30`).

Entries with `stream: true` acquire from the streaming pool; entries with `stream: false` acquire
from the static pool. If the target pool has no free channel, the new sound does not start and no
existing sound is evicted.

**Postconditions**: Streaming music cannot exhaust the pool for short static sound effects, and
short effects cannot exhaust the streaming pool.

Provenance: source_suggested. Kind: semantic. Confidence: medium. Experiment: CSND-EXP-006.

### CSND-CHN-002: Looping modes

**Observer**: a player hearing ambient, music, or repeating entity sounds.

**Inputs**: sound instance `looping` flag, `delay` integer (ticks), and entry `stream` flag.

**Behavior**:

- When `looping` is `true` and `delay == 0`, the sound loops automatically (backend loop flag for
  static buffers, looping stream for streaming entries).
- When `looping` is `true` and `delay > 0`, the sound plays once without backend looping; after its
  channel finishes and passes its minimum lifetime (CSND-CHN-003), the client re-queues it for
  `current_tick + delay`.

**Postconditions**: Delayed looping sounds insert a silent gap of at least `delay` ticks between
plays.

Provenance: source_suggested. Kind: semantic. Confidence: medium. Experiment: CSND-EXP-006.

### CSND-CHN-003: Minimum tracked lifetime

**Observer**: a caller checking whether a sound instance is active.

**Inputs**: a sound instance started at client tick `t_0`.

**Behavior**: The client records a minimum removal tick of `t_0 + 20`. A stopped channel handle is
not removed from active tracking until `current_tick >= t_0 + 20`.

**Postconditions**: Very short sounds remain tracked for at least 20 client ticks.

Provenance: source_suggested. Kind: semantic. Confidence: medium. Experiment: CSND-EXP-006.

### CSND-CHN-004: Pause and resume

**Observer**: a player opening and closing the pause menu in singleplayer.

**Inputs**: transition into or out of the paused state.

**Behavior**: When entering pause (singleplayer, pausing screen open, not published to LAN), the
client pauses every active channel whose category is neither `music` nor `ui`. During pause, the
client stops ticking world sounds and only reaps finished `music` channels. When leaving pause, the
client resumes paused channels.

**Postconditions**: UI clicks and background music continue while paused; world sounds freeze and
resume cleanly.

Provenance: source_suggested. Kind: semantic. Confidence: medium. Experiment: CSND-EXP-006.

### CSND-CHN-005: Disconnect and world teardown

**Observer**: a player disconnecting from a server or changing worlds with sound stop enabled.

**Inputs**: level teardown with stop flag set.

**Behavior**: The client stops all active channels, releases both channel pools' active handles, and
clears all queued sounds, ticking sounds, delayed sounds, and minimum lifetime records.

**Postconditions**: No sound from the previous world continues playing after disconnect.

Provenance: source_suggested. Kind: semantic. Confidence: medium. Experiment: CSND-EXP-006.

### CSND-CHN-006: Streaming buffer depth

**Observer**: a player listening to streaming audio without dropouts.

**Inputs**: a streaming audio source with decoded PCM format `(sample_size_bits, channels,
sample_rate)`.

**Behavior**: The client queues `4` buffers ahead per streaming channel. Each buffer holds
`floor(1.0 * (sample_size_bits / 8.0) * channels * sample_rate)` bytes (1 second of audio). On
each tick, processed buffers are removed and replaced from the stream until end-of-stream.

**Postconditions**: Streaming playback remains buffered up to 4 seconds ahead.

Provenance: source_suggested. Kind: semantic. Confidence: medium. Experiment: CSND-EXP-006.

---

## 7. Local client-caused sounds

### CSND-LOC-001: UI button and interface sounds

**Observer**: a player clicking GUI controls.

**Inputs**: a UI sound event triggered by a widget or screen.

**Behavior**: The client plays the sound in category `ui` (`10`), with `attenuation: none`,
`relative: true`, position `(0, 0, 0)`, unseeded random source, default pitch `1.0`, and default
volume `0.25` (unless the caller supplies explicit values).

**Postconditions**: UI sounds remain audible regardless of player position and continue while
paused (CSND-CHN-004).

Provenance: source_suggested. Kind: semantic. Confidence: medium. Experiment: CSND-EXP-007.

### CSND-LOC-002: Block break and block hit sounds

**Observer**: a player breaking or hitting blocks.

**Inputs**: a locally predicted block break or clientbound `level_event` `2001` (break) or `2020`
(hit) with block position `pos` and block state.

**Behavior**:

- For break (`2001` or local break prediction), if the block is not air and its block sound set
  defines `break_sound`, the client plays `break_sound` in category `block` (`4`) at
  `pos + (0.5, 0.5, 0.5)` with `volume = (v + 1.0) / 2.0`, `pitch = p * 0.8`,
  `distance_delay: false`, and a random source drawn from the client world's random generator. See
  [client-block-breaking.md](client-block-breaking.md), `CBK-EFF-001`.
- For hit (`2020`), if the block is not air and its block sound set defines `hit_sound`, the client
  plays `hit_sound` in category `block` (`4`) at `pos + (0.5, 0.5, 0.5)` with
  `volume = (v + 1.0) / 8.0`, `pitch = p * 0.5`, `distance_delay: false`, and an unseeded random
  source. See [client-block-breaking.md](client-block-breaking.md), `CBK-EFF-004` and `CBK-SRV-008`.

Here `v` and `p` are the base `volume` and `pitch` of the block's sound set.

**Postconditions**: Block break and hit sounds match the block's sound set parameters.

Provenance: source_suggested. Kind: semantic. Confidence: medium. Experiment: CSND-EXP-007.

### CSND-LOC-003: Item pickup and experience orb pickup sounds

**Observer**: a player collecting or watching another player collect an item or orb.

**Inputs**: clientbound `take_item_entity` naming item/orb entity `from` and collector entity `to`.

**Behavior**: If `from` exists in the client world, `from` is not silent, and `to` is absent or not
silent:

- For an experience orb, the client plays `minecraft:entity.experience_orb.pickup` in category
  `player` (`7`) at `from`'s position with `volume = 0.1`,
  `pitch = (r1 - r2) * 0.35 + 0.9`, and `distance_delay: false`.
- For any other picked-up entity (such as an item entity or a collectible arrow), the client plays
  `minecraft:entity.item.pickup` in category `player` (`7`) at `from`'s position with
  `volume = 0.2`, `pitch = (r1 - r2) * 1.4 + 2.0`, and `distance_delay: false`.

Here `r1` and `r2` are independent uniform random floats in `[0.0, 1.0)`. Note that the server
sends no `sound` packet for item pickups ([server-sounds.md](server-sounds.md), `SSND-PCK-001`).

**Postconditions**: Every viewer tracking the pickup hears the pickup sound locally.

Provenance: source_suggested. Kind: semantic. Confidence: medium. Experiment: CSND-EXP-007.

### CSND-LOC-004: Related client-triggered sound cross-references

**Observer**: a player placing blocks.

**Inputs**: local block placement events specified in [block-placing.md](block-placing.md).

**Behavior**: Local block placement sound prediction follows [block-placing.md](block-placing.md)
(`PLC-PLA-004`, `PLC-PLA-005`).

**Postconditions**: Predicted block placement sounds stay consistent with this mixer and attenuation
model.

Provenance: source_suggested. Kind: semantic. Confidence: medium. Experiment: CSND-EXP-007.

---

## 8. Experiments

All experiments below are planned verification runs against the vanilla client. Only CSND-EXP-008
has run.

### CSND-EXP-001: `sounds.json` stacking and validation

1. Load a base resource pack defining `minecraft:custom.test` with two file entries and a subtitle.
2. Layer a second pack with `replace: false` adding a third file and a different subtitle; verify
   all three files can play and the first subtitle remains.
3. Change the second pack to `replace: true`; verify only the third file plays and the second
   subtitle replaces the first.
4. Set `volume: 0.0`, `pitch: 0.0`, `weight: 0`, and `type: "invalid"` in separate runs; verify each
   malformed `sounds.json` logs a warning and is skipped.
5. Reference a missing `.ogg` file; verify a warning is logged and the other entries remain usable.

### CSND-EXP-002: Recursive `type: "event"` weighting

1. Define event `test:inner` with two entries totaling weight `10`.
2. Define event `test:outer` with one `type: "file"` entry of weight `10` and one `type: "event"`
   entry pointing to `test:inner` with wrapper `weight: 1`, `volume: 0.5`, `pitch: 1.5`,
   `stream: true`.
3. Trigger `test:outer` 1000 times and confirm the selection split matches `10:10` (50/50), not
   `10:1`.
4. Confirm sounds chosen through `test:inner` play with multiplied volume and pitch and use a
   streaming channel.

### CSND-EXP-003: Categories, gain, pitch clamping, and mute skip

1. Send `sound` packets for each category ordinal `0..10` while toggling each slider to `0%` and
   `100%`.
2. Send a `sound` packet with `volume: 2.0` and `pitch: 4.0`; verify gain caps at `1.0`, pitch caps
   at `2.0`, and audible range reaches `32` blocks.
3. Send a `sound` packet with `volume: 0.5` and `pitch: 0.1`; verify pitch floors at `0.5`.
4. Mute `block`, play a block sound with subtitles enabled, and verify the subtitle appears while no
   channel is consumed.

### CSND-EXP-004: Sound packets and stop filtering

1. Send `sound` with inline sound event (`holder = 0`, optional range present and absent) and
   registry ID (`holder > 0`).
2. Send `sound` with fixed-point coordinates including negative fractions (for example, `-1` and
   `4`) and confirm decoded playback positions.
3. Send `sound_entity` for a moving entity and confirm the sound follows it, and stops when the
   entity is removed.
4. Send `stop_sound` with flags `0x00`, `0x01`, `0x02`, and `0x03` while multiple sounds play and
   verify exactly the matching instances stop.

### CSND-EXP-005: Attenuation, listener pose, and delay

1. Play a positional sound with `volume: 1.0`, default `attenuation_distance: 16`, and walk from
   distance `0` to `17` blocks; confirm uniform loudness inside `1` block, linear fade to `16`, and
   silence beyond `16`.
2. Rotate the camera 90 degrees left and right and confirm stereo panning follows camera heading.
3. Play a positional sound with `volume: 2.0` and an inline `fixed_range: 5.0`; verify the client
   attenuates using `32.0`, not `5.0`.
4. Trigger a local sound with `distance_delay: true` at distances `9.9`, `10.0`, and `20.0` blocks
   from the camera; confirm `9.9` and `10.0` play immediately while `20.0` starts after `10` client
   ticks (`floor((20.0 / 40.0) * 20.0)`).

### CSND-EXP-006: Pools, pause, and disconnect

1. Trigger 30 simultaneous static sounds and verify static channel count caps at the pool limit.
2. Open the pause screen in singleplayer while music, UI, and block sounds play; verify block sounds
   pause while music and UI continue, and block sounds resume on close.
3. Disconnect while looping sounds play and verify all audio stops immediately.

### CSND-EXP-007: Local UI, block, and pickup sounds

1. Click a GUI button while paused and verify category `ui` plays at volume `0.25`.
2. Break and hit a stone block and confirm sounds match CSND-LOC-002.
3. Pick up an item entity and an experience orb and confirm `minecraft:entity.item.pickup` and
   `minecraft:entity.experience_orb.pickup` play with no server `sound` packet.

### CSND-EXP-008: A category that is not in the table

1. Connect the vanilla client through the injector with `hud-frames.txt` and `hud-sound-input.txt`
   of `tools/vanilla-server/experiments/display-packets`. Its `README.md` gives the command lines.
2. Send `sound` with the category ordinal `10`, then `11`, then `-1`, each in a new connection.
3. Do step 2 again for `sound_entity` and for `stop_sound`.

Result: the client stays connected with the ordinal `10`. With `11` and `-1`, the client closes the
connection with a decode error.

---

## 9. Unresolved

- Exact subtitle display duration, fade timing, and the observable effect of the `10`-tick looping
  subtitle notification interval.
- Observable differences produced by toggling the directional audio (HRTF) option across audio
  backends.
- Audio device hot-swap detection timing and fallback device selection order on disconnect.
- Whether `stop_sound` with flags `0x00` clears runtime per-category gain multipliers (such as sound
  fades) or only active channels.
- Complete list of vanilla client sound instance kinds that enable silent start (CSND-CAT-004) and
  every caller that updates runtime category gain `g(c)` (CSND-CAT-002).
- Handling of cyclic `type: "event"` references and forward references to events declared later in
  the same resource pack stack.
- Whether `sound_entity` dropped for an unknown entity ID is silently discarded when entity spawn
  arrives later in the same tick.
