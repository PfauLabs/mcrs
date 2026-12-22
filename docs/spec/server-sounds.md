# Server sounds: behavioural specification

Version: see `assets/minecraft/version.json`.

This document states how the vanilla server encodes and broadcasts clientbound sound packets,
filters recipients by dimension and range, excludes or includes the acting player, applies block
sound set formulas, and emits item pickup feedback. The client decoding, mixing, attenuation, and
channel rules are in [client-sound.md](client-sound.md). This document does not prescribe an
architecture.

## 0. Conventions

### 0.1 Terms

- **Server**, **client**, **vanilla client**, **vanilla server**, **clientbound**: as
  `login.md`, section 0.1, defines them.
- **Observer**: a player connected to the server in the same dimension who is not the acting
  player.
- **Acting player**: the player whose action triggers a sound or block event.
- **Excluded player**: an optional player omitted from a broadcast even when inside the broadcast
  range and dimension.
- **Sound event**: a registry entry or inline value containing a resource identifier (`sound_id`)
  and an optional fixed broadcast range (`range`).
- **Sound category**: one of the 11 named categories with wire ordinals `0` through `10`
  ([client-sound.md](client-sound.md), `CSND-CAT-001`).
- **Block sound set**: the data-pack record for a block state containing base `volume`, base
  `pitch`, and optional sound events `break_sound`, `step_sound`, `place_sound`, `hit_sound`, and
  `fall_sound`.
- **Single-encode fanout**: constructing one wire packet payload per broadcast event and sending
  that payload to every qualifying recipient.

### 0.2 Provenance, kind and observer

The labels of [registry.md](registry.md), section 0.3, apply. The rule kinds are those of
[README.md](README.md), section "Semantics, not accidents".

The observer of each rule is the vanilla client (bytes on the wire) or a player in normal play
comparing what the acting player and nearby observers hear.

Every rule derived from the reference carries `source_suggested` until a black-box experiment
against the vanilla game confirms it. Rules already confirmed in
[block-placing.md](block-placing.md) or [block-breaking.md](block-breaking.md) are cited directly.

### 0.3 ID prefixes

| Prefix | Subject |
|--------|---------|
| `SSND-NET` | wire encoding, coordinate truncation, and seed generation |
| `SSND-BND` | broadcast range, dimension filtering, and single-encode fanout |
| `SSND-EXC` | actor exclusion versus actor inclusion rules |
| `SSND-BLK` | block sound set validation and volume/pitch formulas |
| `SSND-PCK` | item pickup sound semantics |
| `SSND-EXP` | planned experiments against the vanilla server |

### 0.4 Scope

In scope:

- server encoding of `sound`, `sound_entity`, and `stop_sound`;
- broadcast radius, dimension filter, and shared packet fanout;
- actor exclusion and inclusion rules for actions that clients predict or do not predict;
- block sound set fields, defaults, ranges, and formulas for break, place, step, hit, and fall;
- item pickup sound delivery via `take_item_entity`.

Out of scope:

- client resource loading, category sliders, attenuation, and channels
  ([client-sound.md](client-sound.md));
- command syntax for `/playsound` and `/stopsound`;
- global level events (such as wither spawn or ender dragon death) using `global_sound_events`;
- sound-producing logic for specific mobs, note blocks, jukeboxes, or explosions.

### 0.5 Constants

| Value | Data | Rule |
|-------|------|------|
| `sound` clientbound play packet ID | `120` | SSND-NET-001 |
| `sound_entity` clientbound play packet ID | `119` | SSND-NET-001 |
| `stop_sound` clientbound play packet ID | `122` | SSND-NET-001 |
| Coordinate fixed-point multiplier | `8.0` (truncated to `i32`) | SSND-NET-002 |
| Default sound broadcast range | `16.0` blocks | SSND-BND-002 |
| Scaled sound broadcast range (`volume > 1.0`) | `16.0 * volume` blocks | SSND-BND-002 |
| `level_event` broadcast range | `64.0` blocks | SSND-BND-004 |
| Block sound set `volume` range (default `1.0`) | `[1.0E-5, 10.0]` | SSND-BLK-001 |
| Block sound set `pitch` range (default `1.0`) | `[1.0E-5, 2.0]` | SSND-BLK-001 |

---

## 1. Wire encoding and seed generation

### SSND-NET-001: Clientbound sound packet formats

**Observer**: the vanilla client receiving play packets.

**Inputs**: a server sound emission or stop command.

**Behavior**: The server emits clientbound sound packets using the exact play-state IDs and field
layouts defined in [client-sound.md](client-sound.md):

- `sound` (ID `120`): sound event holder, category ordinal (`0..10`), three big-endian `i32`
  fixed-point coordinates, `f32` volume, `f32` pitch, `i64` seed (`CSND-NET-002`).
- `sound_entity` (ID `119`): sound event holder, category ordinal (`0..10`), VarInt network entity
  ID, `f32` volume, `f32` pitch, `i64` seed (`CSND-NET-003`).
- `stop_sound` (ID `122`): 1-byte flags (`0x01` has category, `0x02` has sound ID), optional
  category ordinal, optional sound identifier (`CSND-NET-004`).

For a sound event registered in `minecraft:sound_event`, the server sends holder ID
`registry_id + 1`. For an unregistered inline sound event, the server sends holder ID `0` followed
by `sound_id` and optional `range`. The command `/playsound` always sends the inline form with no
`range`, also for a registered sound event.

**Postconditions**: Every encoded packet decodes cleanly on a vanilla client.

Provenance: source_suggested_black_box_confirmed (`docs/spec/fixtures/display-packets/sound.json`).
Kind: wire. Confidence: high.

### SSND-NET-002: Fixed-point coordinate encoding

**Observer**: the vanilla client decoding a `sound` packet.

**Inputs**: world coordinates `(x, y, z)` as `f64` values.

**Behavior**: The server multiplies each coordinate by `8.0` and truncates toward zero into a
signed 32-bit integer:

- `x_wire = trunc_i32(x * 8.0)`
- `y_wire = trunc_i32(y * 8.0)`
- `z_wire = trunc_i32(z * 8.0)`

Truncation toward zero means `-0.1 * 8.0 = -0.8` encodes as `0`, and `-1.5 * 8.0 = -12.0` encodes
as `-12`. For block-position sound calls, the server first converts integer block position
`(bx, by, bz)` to its center `(bx + 0.5, by + 0.5, bz + 0.5)` before encoding.

**Postconditions**: Coordinates have `1/8`-block resolution on the wire.

Provenance: source_suggested_black_box_confirmed for the truncation
(`docs/spec/fixtures/display-packets/sound.json`), source_suggested for the block centre.
Kind: wire. Confidence: medium. Experiment: SSND-EXP-001.

### SSND-NET-003: Shared broadcast seed generation

**Observer**: two vanilla clients receiving the same broadcast.

**Inputs**: one server sound emission without an explicit seed.

**Behavior**: The server generates one random signed 64-bit integer `seed` for the broadcast and
places that exact value into the single packet sent to all qualifying recipients.

**Postconditions**: All recipients of the same broadcast select the same sound variant when their
resource packs match.

Provenance: source_suggested. Kind: wire. Confidence: medium. Experiment: SSND-EXP-002.

---

## 2. Broadcast filtering and fanout

### SSND-BND-001: Dimension filter and strict distance check

**Observer**: players in the same and different dimensions at varying distances from a sound.

**Inputs**: excluded player `except` (nullable), origin `(x, y, z)`, broadcast `range`, target
`dimension`, and connected players.

**Behavior**: A connected player `p` receives the broadcast packet if and only if all three
conditions hold:

1. `p` is not `except`.
2. `p`'s current dimension equals `dimension`.
3. `(x - p.x)^2 + (y - p.y)^2 + (z - p.z)^2 < range * range`, where `(p.x, p.y, p.z)` is `p`'s
   position (feet position).

A player at distance exactly equal to `range` does not receive the packet.

**Postconditions**: Only non-excluded players strictly within `range` blocks in the same dimension
receive the packet.

Provenance: source_suggested. Kind: semantic. Confidence: medium. Experiment: SSND-EXP-002.

### SSND-BND-002: Effective broadcast range

**Observer**: an observer positioned near the audible boundary of a sound.

**Inputs**: a sound event (with optional `fixed_range`) and requested `volume`.

**Behavior**: The server computes the broadcast range `R` as:

- If `fixed_range` is present: `R = fixed_range`.
- Otherwise, if `volume > 1.0`: `R = 16.0 * volume`.
- Otherwise: `R = 16.0`.

This matches [block-placing.md](block-placing.md), `PLC-PLA-006`. For `sound_entity`, the origin
`(x, y, z)` used for distance filtering is the source entity's position at broadcast time.

**Postconditions**: Quiet sounds (`volume < 1.0`) still broadcast to `16.0` blocks unless overridden
by `fixed_range`.

Provenance: source_suggested. Kind: semantic. Confidence: medium. Experiment: SSND-EXP-002.

### SSND-BND-003: Single-encode fanout

**Observer**: the vanilla client (bytes on the wire).

**Inputs**: one sound broadcast targeting `k` qualifying players.

**Behavior**: All `k` qualifying players receive identical packet bytes (same sound holder,
category, coordinates or entity ID, volume, pitch, and seed). Encoding the packet once and sharing
the encoded bytes produces the exact wire bytes required for every recipient.

**Postconditions**: Every recipient receives the identical packet payload.

Provenance: source_suggested. Kind: semantic. Confidence: medium. Experiment: SSND-EXP-002.

### SSND-BND-004: Level event broadcast range

**Observer**: an observer near a block break or block hit event.

**Inputs**: a non-global `level_event` (such as type `2001` for block break or `2020` for block
hit) at integer block coordinates `pos`.

**Behavior**: The server broadcasts the `level_event` packet using a fixed range of `64.0` blocks
from the integer corner `(pos.x, pos.y, pos.z)`, filtered by dimension and optional excluded player
(SSND-BND-001). See [block-breaking.md](block-breaking.md), `BRK-BRK-006` (type `2001`) and
`BRK-SRV-004` (type `2020`).

**Postconditions**: Block break and hit level events reach players farther away than `sound`
packets at default volume.

Provenance: source_suggested. Kind: semantic. Confidence: medium. Experiment: SSND-EXP-003.

---

## 3. Actor exclusion semantics

### SSND-EXC-001: Actions that exclude the acting player

**Observer**: an acting player and a nearby observer in the same dimension.

**Inputs**: an action performed by a player that the vanilla client predicts locally.

**Behavior**: The server sets `except = acting_player` so that the acting player receives no
duplicate packet while nearby observers within range receive the packet:

- Block placement `sound` packet ([block-placing.md](block-placing.md), `PLC-PLA-004`).
- Ordinary single-part block break `level_event` `2001` ([block-breaking.md](block-breaking.md),
  `BRK-BRK-004`).
- Player-emitted sounds triggered through player movement actions that predict locally, including
  footsteps (`step_sound`), muffled footsteps, block fall landing (`fall_sound`), and swim splashes.

**Postconditions**: The acting player hears only its local prediction; nearby observers hear the
server-broadcast sound.

Provenance: source_suggested. Kind: semantic. Confidence: medium. Experiment: SSND-EXP-003.

### SSND-EXC-002: Actions that include the acting player

**Observer**: an acting player and a nearby observer in the same dimension.

**Inputs**: an action that the vanilla client does not predict locally, or an entity sound emitted
by a non-player entity.

**Behavior**: The server sets `except = null` so that both the acting player (if in range) and
nearby observers receive the packet:

- Block hit `level_event` `2020` during mining ([block-breaking.md](block-breaking.md), `BRK-SRV-004`;
  [client-block-breaking.md](client-block-breaking.md), `CBK-EFF-004` and `CBK-SRV-008`).
- Non-predicted player sounds such as level-up (`minecraft:entity.player.levelup`) and
  server-authoritative attack sounds.
- All sounds emitted by non-player entities.
- Item pickup notification via `take_item_entity` (SSND-PCK-001).

**Postconditions**: The acting player receives the authoritative packet when within range.

Provenance: source_suggested. Kind: semantic. Confidence: medium. Experiment: SSND-EXP-003.

---

## 4. Block sound sets and formulas

### SSND-BLK-001: Block sound set schema and bounds

**Observer**: a data-pack author and the server validating registries.

**Inputs**: a `block_sound_set` entry from a data pack.

**Behavior**: A block sound set contains:

- `volume`: float in `[1.0E-5, 10.0]`, default `1.0`.
- `pitch`: float in `[1.0E-5, 2.0]`, default `1.0`.
- `break_sound`: optional sound event holder.
- `step_sound`: optional sound event holder.
- `place_sound`: optional sound event holder.
- `hit_sound`: optional sound event holder.
- `fall_sound`: optional sound event holder.

Values outside the `volume` or `pitch` ranges are rejected during registry validation. When a
specific optional sound event is absent, the corresponding action emits no sound.

**Postconditions**: Each block sound set provides validated base multipliers and up to five sound
events.

Provenance: source_suggested. Kind: semantic. Confidence: medium. Experiment: SSND-EXP-004.

### SSND-BLK-002: Block sound volume and pitch formulas

**Observer**: a nearby observer and the vanilla client.

**Inputs**: a block sound set with base `volume` `v` and base `pitch` `p`.

**Behavior**: Each block interaction uses the exact formula and category below:

| Action | Sound key | Delivery | Category | Position | Volume | Pitch | Excluded player |
|--------|-----------|----------|----------|----------|--------|-------|-----------------|
| Place | `place_sound` | `sound` packet | `block` (`4`) | block center | `(v + 1.0) / 2.0` | `p * 0.8` | placer |
| Break | `break_sound` | `level_event` `2001` | `block` (`4`) (client) | block corner on wire; center on client | `(v + 1.0) / 2.0` | `p * 0.8` | breaker (ordinary blocks) |
| Hit | `hit_sound` | `level_event` `2020` | `block` (`4`) (client) | block corner on wire; center on client | `(v + 1.0) / 8.0` | `p * 0.5` | none |
| Step (primary) | `step_sound` | `sound` packet | `player` (`7`) for players; the entity's own sound category otherwise | entity position | `v * 0.15` | `p` | acting player |
| Step (muffled secondary) | `step_sound` | `sound` packet | `player` (`7`) for players; the entity's own sound category otherwise | entity position | `v * 0.05` | `p * 0.8` | acting player |
| Fall landing | `fall_sound` | `sound` packet | `player` (`7`) for players; the entity's own sound category otherwise | entity position | `v * 0.5` | `p * 0.75` | acting player |

For fall landing, the server reads the block at `(floor(entity.x), floor(entity.y - 0.2),
floor(entity.z))`. Fall landing emits no sound if the entity is silent or that block is air. For
block place, see [block-placing.md](block-placing.md), `PLC-PLA-005`.

**Postconditions**: All block-derived sounds match vanilla volume, pitch, category, and exclusion
semantics.

Provenance: source_suggested. Kind: semantic. Confidence: medium. Experiment: SSND-EXP-004.

---

## 5. Item pickup sound

### SSND-PCK-001: Pickup delivery via `take_item_entity`

**Observer**: the collector and a nearby observer tracking the item entity.

**Inputs**: a player collecting an item entity, an experience orb, or another collectible entity
(such as a collectible arrow).

**Behavior**: The server sends no `sound` or `sound_entity` packet for
`minecraft:entity.item.pickup` or `minecraft:entity.experience_orb.pickup`. Instead, the server
sends `take_item_entity` to every player tracking the collected entity, including the collector
([item-entity.md](item-entity.md), `IEN-PCK-004`). Each receiving client plays the pickup sound
locally ([client-sound.md](client-sound.md), `CSND-LOC-003`):

- Non-orb pickup (item entity or collectible arrow): `minecraft:entity.item.pickup`, category
  `player` (`7`), `volume = 0.2`, `pitch = (r1 - r2) * 1.4 + 2.0`.
- Experience orb pickup: `minecraft:entity.experience_orb.pickup`, category `player` (`7`),
  `volume = 0.1`, `pitch = (r1 - r2) * 0.35 + 0.9`.

If the collected entity or collector is marked silent, the client suppresses the sound.

**Postconditions**: Both the collector and every viewer tracking the item hear a single pickup
sound without an extra `sound` packet on the wire.

Provenance: source_suggested. Kind: semantic. Confidence: medium. Experiment: SSND-EXP-005.

---

## 6. Experiments

All experiments below are planned verification runs against the vanilla server and have not run.

### SSND-EXP-001: Wire encoding and coordinate truncation

1. Trigger a `sound` packet at negative fractional coordinates (for example, `(-0.1, 64.0, -1.5)`).
2. Capture the clientbound `sound` packet bytes for a nearby observer.
3. Verify the integer coordinates on the wire are `(0, 512, -12)` (truncation toward zero), not
   `(-1, 512, -12)`.
4. Trigger a sound with an inline sound event containing `range` and verify holder ID `0` with the
   identifier, boolean `true`, and big-endian `f32` range.

### SSND-EXP-002: Range boundary, dimension filter, and shared seed

1. Place observer A at distance `15.9` blocks, observer B at distance `16.0` blocks, observer C at
   distance `16.1` blocks, and observer D in another dimension.
2. Trigger a sound with `volume: 1.0` and no fixed range.
3. Verify only observer A receives `sound`; B, C, and D receive nothing.
4. Place two observers within range, trigger one sound with multiple variants, and confirm both
   captured packets contain the exact same `seed` bytes.
5. Repeat with `volume: 2.0` (expect range `32.0`) and with a fixed-range sound event (expect the
   fixed range).

### SSND-EXP-003: Two-client actor exclusion and inclusion

1. Connect two clients (actor and observer) standing 3 blocks apart on stone.
2. Have the actor place a stone block; verify the observer receives `sound` (category `4`, volume
   `1.0`, pitch `0.8`) and the actor receives no `sound`.
3. Have the actor break a stone block; verify the observer receives `level_event` `2001` and the
   actor receives none.
4. Have the actor walk and jump-land on stone; verify the observer receives `sound` packets with
   category `7` for step (`volume: 0.15`, `pitch: 1.0`) and fall (`volume: 0.5`, `pitch: 0.75`),
   and the actor receives none.
5. Have the actor mine a block without breaking it; verify both actor and observer receive
   `level_event` `2020`.

### SSND-EXP-004: Block sound set formulas with non-unit multipliers

1. Load a data pack defining a custom block sound set with `volume: 0.6` and `pitch: 1.4`.
2. Capture placement, step, and fall `sound` packets from an observer.
3. Verify placement uses `volume: 0.8`, `pitch: 1.12`; step uses `volume: 0.09`, `pitch: 1.4`; and
   fall uses `volume: 0.3`, `pitch: 1.05`.
4. Omit `place_sound` and verify placement sends no `sound` packet.

### SSND-EXP-005: Two-client item pickup sound verification

1. Connect two clients (collector and observer) tracking one dropped item entity.
2. Have the collector pick up the item.
3. Capture all clientbound packets on both connections.
4. Verify both clients receive `take_item_entity` and neither client receives a `sound` or
   `sound_entity` packet for `minecraft:entity.item.pickup`.

---

## 7. Unresolved

- Exact wire behavior when non-finite or out-of-range `f64` coordinates (beyond `i32` bounds after
  multiplying by `8.0`) are passed to `sound` encoding.
- Exact step-distance accumulation threshold and block-tag rules (such as inside-step and
  combination-step blocks, sneaking suppression, and amethyst crystal chime cadence) that trigger
  footstep emissions.
- Complete classification of which vanilla events emit `sound` versus `sound_entity`.
- Vanilla versus mcrs behavior for partial item pickup sound under the intentional deviation
  recorded in [item-entity.md](item-entity.md), `IEN-PCK-005`.
- Whether any block fall sounds use a position offset other than `floor(y - 0.2)` when landing on
  slabs, carpets, or fences.
