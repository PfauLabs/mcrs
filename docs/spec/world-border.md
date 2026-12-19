# World border on the wire: behavioural specification

Version: see `assets/minecraft/version.json`.

This document states the clientbound packets that carry the world border, from protocol 772 to
protocol 778. The damage of the border is in `environment-damage.md`, ENV-BRD-001 and
ENV-BRD-002. The time at which the server sends `initialize_border` after a change of dimension
is in `dimension-change.md`.

## 0. Conventions

### 0.1 Terms

- **Server**, **client**, **vanilla client**, **clientbound**: as `login.md`, section 0.1, defines
  them.
- **Border**: as `environment-damage.md`, section 0.1, defines it.
- **Size**: the length in blocks of a side of the border square.
- **Change of size**: a change of the size from an old size to a new size over a time. The size
  changes linearly over that time.
- **Warning distance**: the distance in blocks at which the client shows the border warning to a
  player.
- **Warning time**: the look-ahead time of the warning. When the border moves, the client shows
  the warning to a player that the border reaches within that time.

### 0.2 Wire types

VarInt has the form of `login.md`, section 0.2. Double has the form of `commands-packet.md`,
section 0.2. This type is also used:

| Type | Form |
|------|------|
| VarLong | a Long in the variable-length form of VarInt, with at most 10 bytes |

### 0.3 Provenance and confidence

The labels of `registry.md`, section 0.3, apply. The kinds of rule are those of `README.md`,
section "Semantics, not accidents".

### 0.4 Artefacts cited

- `crates/data/protocol/mcrs_minecraft_protocol_translation_core/tests/fixtures/772.cap`: a recorded
  session of a 1.21.8 client (protocol 772) with a vanilla server.
- `crates/data/protocol/mcrs_minecraft_protocol_translation_core/tests/fixtures/778.cap`: a recorded
  session of a 26.4 client (protocol 778) with a vanilla server.

### 0.5 ID prefixes

| Prefix | Subject |
|--------|---------|
| `WBD-NET` | the packets of the world border |

---

## 1. Packets

### WBD-NET-001: Initialize the border

- **Observer:** the vanilla client.
- **Behavior:** `initialize_border` has these fields, in this order:

| # | Field | Wire form | Value |
|---|-------|-----------|-------|
| 1 | centre x | Double | the block coordinate x of the centre |
| 2 | centre z | Double | the block coordinate z of the centre |
| 3 | old size | Double | the size now |
| 4 | new size | Double | the size at the end of the change of size |
| 5 | time of the change | VarLong | the time to the end of the change of size; 0 when no change runs |
| 6 | absolute maximum size | VarInt | the largest distance of an edge of the border from the coordinate 0 |
| 7 | warning distance | VarInt | blocks |
| 8 | warning time | VarInt | WBD-NET-003 |

- **Versions:** the fields and their order are the same from 772 to 778. WBD-NET-003 states the
  unit of each time.
- **Default border:** the vanilla server sends the centre 0, 0, the old size and the new size
  59999968, the time 0, the absolute maximum size 29999984 and the warning distance 5. The
  warning time is 300 in 778 and 15 in 772.

Provenance: `source_suggested_black_box_confirmed` (the two fixtures of section 0.4) for 772 and
778. `source_suggested` for the versions between them. Kind: wire. Confidence: high at 772 and
778, medium between them.

### WBD-NET-002: Changes of the border

- **Observer:** the vanilla client.
- **Behavior:** these packets change one part of the border. The fields of each packet are in
  this order:

| Packet | Fields |
|--------|--------|
| `set_border_center` | centre x: Double; centre z: Double |
| `set_border_lerp_size` | old size: Double; new size: Double; time of the change: VarLong |
| `set_border_size` | size: Double. No change of size runs after it. |
| `set_border_warning_delay` | warning time: VarInt |
| `set_border_warning_distance` | warning distance: VarInt |

- **Versions:** the fields and their order are the same from 772 to 778.

Provenance: `source_suggested`. Kind: wire. Confidence: medium.

### WBD-NET-003: Units of the times

- **Observer:** a player near a border that moves.
- **Behavior:** the unit of each time depends on the version:

| Versions | Time of the change | Warning time |
|----------|--------------------|--------------|
| 774 to 778 | ticks | ticks |
| 772 to 773 | milliseconds | seconds |

- **Hops:** `translation-773.md` changes both units: TR773-PLAY-003 for the time of the change, and
  TR773-PLAY-005 for the warning time. No other hop changes them.

Provenance: `source_suggested_black_box_confirmed` (the two fixtures of section 0.4: the warning
time of the default border is 15 in 772 and 300 in 778) for the warning time at the ends.
`source_suggested` for the time of the change and for the versions between the ends. Kind: wire.
Confidence: medium.

---

## 2. Known vanilla quirks

None.

## 3. Intentional deviations

None.

## 4. Unresolved

- **WBDQ-01: Times of a change** (WBD-NET-001, WBD-NET-003). Run `worldborder set 100 10s` on a
  26.4 server, and `worldborder set 100 10` on a 1.21.8 server. Record `set_border_lerp_size` with
  `tools/mcrs_minecraft_client_recorder`. Confirm 200 ticks in 26.4 and 10000 milliseconds in
  1.21.8.
- **WBDQ-02: Packets of a change** (WBD-NET-002). Run each `worldborder` command on a 26.4 server
  and record the packets. Confirm the field order of each packet.
