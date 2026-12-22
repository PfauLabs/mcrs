# Status effects in the client: behavioural specification

| Field | Value |
|-------|-------|
| Version | see `assets/minecraft/version.json` |

This document states how the client holds the status effects that the server sends, how it counts
them down between packets, and the blend state and the strength values that the fog reads. It
then states the fog of the effects blindness, darkness and night vision. The document does not
prescribe an architecture.

## 0. Conventions

### 0.1 Terms

- **Tick**, **frame**, **partial tick** (`pt`), **camera entity** and **local player**: as
  `client-camera.md`, section 0.1, defines them.
- **Render distance** (`r`), **fog parameters** (`C`, `es`, `ee`, `rs`, `re`, `se`, `ce`),
  **camera medium**, `lerp(t, a, b)`, `ramp(d, s, e)` and **image value**: as `client-fog.md`,
  section 0.1, defines them.
- **Effect kind**, **amplifier**, **duration**, **infinite duration** (`−1`), **hidden effect**,
  **ambient**, **visible** and **icon**: as `status-effects.md`, section 0.1, defines them.
- **Held effect**: an effect that the client stores for one entity (CEFX-STO-001). It has an
  effect kind, an amplifier, a duration, the flags ambient, visible and icon, and a blend state.
- **Hold**: the client holds an effect kind for an entity when it has a held effect of that kind
  for that entity. The duration of the held effect can be `0`.
- **Client duration** (`d`): the duration of a held effect, as CEFX-TCK-001 counts it.
- **Blend state**: the pair of `f32` values `f` (current) and `f'` (previous) in `[0, 1]` of a held
  effect (CEFX-BLND-001).
- **Blend value** (`B`): the value of the blend state in a frame (CEFX-BLND-001, step 5).
- **Night vision strength** (`N`): a value in `[0.4, 1]` that derives from the held night vision
  effect (CEFX-NV-001).
- **Void darkness factor** (`a`): the value of `client-fog.md`, CFOG-COL-002, step 2.
- **Effect darkness factor** (`a'`): the value that replaces `a` (CEFX-FOG-003).
- `f32` is a 32-bit IEEE 754 value.

### 0.2 Provenance, confidence and observer

The labels of `registry.md`, section 0.3, apply. The kinds of rule are those of `README.md`,
section "Semantics, not accidents". The observer of each rule of section 6 is a player who looks
at the image, or a screenshot of the image.

A parity test compares image values with a tolerance of `1/255`, and fog values, blend values and
night vision strengths with a tolerance of `1e-4`.

### 0.3 Arithmetic

The fog parameters, the fog colour, `f`, `f'`, `B` and `N` are `f32`. Durations are integers.

### 0.4 ID prefixes

| Prefix | Subject |
|--------|---------|
| `CEFX-STO` | the effects that the client holds, and when it drops them |
| `CEFX-TCK` | the client duration |
| `CEFX-BLND` | the blend state of darkness |
| `CEFX-NV` | the night vision strength |
| `CEFX-CAM` | the entity whose effects the fog reads |
| `CEFX-FOG` | the fog of blindness, darkness and night vision |
| `CEFX-TEST` | parity tests |

### 0.5 Scope

In scope: the held effects of each entity that the client holds; the client duration; the blend
state of darkness; the night vision strength; the fog distances and the fog colour of the effects
blindness, darkness and night vision, for every camera medium.

Out of scope, one line for each:

- The packets that the server sends, and when it sends them (`status-effects.md`, section 8).
- The HUD icons and the hearts of the effects (`client-health-hud.md`).
- The lightmap: the brightness of night vision and of the conduit power, the darkness pulse, and
  the option `options.darknessEffectScale`.
- The world darkness of a boss bar, and the boss fog. The world darkness changes `C` of every
  camera medium after CEFX-FOG-003 and before CEFX-FOG-004 and `client-medium-fog.md`,
  CMFG-WATR-003, step 3. `client-boss-bar.md`, CBAR-DARK-002, states it. In this document, its value
  is `0`.
- Each other use of an effect in the client, for example the field of view with `speed`
  (`client-camera.md`).
- The particles of an effect (`status-effects.md`, EFX-NET-005).

### 0.6 Artefacts cited

- `assets/mcrs/reports/packets.json`: the play clientbound ids of `update_mob_effect` (136),
  `remove_mob_effect` (80), `login` (51) and `respawn` (85).
- The registry `minecraft:mob_effect`: `minecraft:blindness`, `minecraft:darkness`,
  `minecraft:night_vision` and `minecraft:fire_resistance`.
- `docs/spec/status-effects.md`, EFX-NET-001 to EFX-NET-007 and EFX-INS-002.
- `docs/spec/client-fog.md` and `docs/spec/client-medium-fog.md`.

---

## 1. Held effects

### CEFX-STO-001: Update of an effect

- **Observer:** a player: the fog, the sky and the HUD follow the effects that the server sends.
- **Inputs:** the packet `update_mob_effect` (play clientbound 136) with the fields of
  `status-effects.md`, EFX-NET-001; the entities that the client holds.
- **Behavior:**
  1. When the entity id of the packet names no entity that the client holds, or names an entity
     that is not a living entity, the client ignores the packet.
  2. When EFX-INS-002 refuses the effect kind for the type of the entity, the client ignores the
     packet.
  3. Else the client holds an effect of that kind for that entity. The held effect has the
     amplifier, the duration and the flags ambient, visible and icon of the packet. It has no
     hidden effect.
  4. When the client already holds an effect of that kind for that entity, the values of the
     packet replace the old values. The client does not merge them as EFX-ADD-002 does. The
     blend state keeps its values (CEFX-BLND-001, step 3). The blend flag has no effect.
  5. When the client holds no effect of that kind for that entity, the blend flag selects the
     start of the blend state (CEFX-BLND-001, step 2).
- **Postconditions:**
  - The client holds at most one effect of each kind for each entity.
  - A packet with a shorter duration or a lower amplifier replaces the held effect.
  - A vanilla server sends the effects of a player only to that player. It sends the effects of a
    living entity also to each player who rides that entity (EFX-NET-002, EFX-NET-006). Thus in
    normal play, the client holds effects only for the local player and for its vehicle.
- **Edge cases:** no effect kind of section 6 is in a tag of EFX-INS-002.

Provenance: `source_suggested`. Kind: semantic. Confidence: high. Experiment: ride a pig. Give
the pig the effect `minecraft:speed` with `/effect give`. Record the packets. The client gets
`update_mob_effect` with the entity id of the pig and no blend flag.

### CEFX-STO-002: Removal of an effect

- **Observer:** a player: the fog of an effect ends when the server removes the effect.
- **Inputs:** the packet `remove_mob_effect` (play clientbound 80): an entity id and an effect
  kind.
- **Behavior:**
  1. When the entity id names a living entity that the client holds, the client drops the held
     effect of that kind for that entity, with its blend state.
  2. Else, or when the client holds no effect of that kind, the packet has no effect.
- **Postconditions:** a later `update_mob_effect` of that kind starts a new held effect
  (CEFX-STO-001, step 5).

Provenance: `source_suggested`. Kind: semantic. Confidence: high.

### CEFX-STO-003: The client drops all effects of an entity

- **Observer:** a player: after a respawn, the fog of an effect shows only when the server sends
  the effect again.
- **Inputs:** the packets `login` (play clientbound 51), `respawn` (play clientbound 85) and
  `remove_entities`; the end of the connection.
- **Behavior:**
  1. A `login` packet and a `respawn` packet each give a new local player. The new local player
     holds no effect. The client does not copy the held effects or their blend states from the
     old local player.
  2. Step 1 applies to each `respawn` packet: after a death, at a change of dimension, and when
     the packet keeps the attributes or the entity data of the player.
  3. When the client removes an entity (`client-entities.md`, CENTS-LIFE-002), it drops all
     held effects of that entity.
  4. When the dimension changes, and when the client leaves the world, the client drops each
     entity with its held effects. The client leaves the world when the connection ends or
     goes back to the configuration state.
- **Postconditions:**
  - After a `respawn` packet, the local player holds the effects of the packets that follow it
    (EFX-NET-007). These packets have no blend flag. Thus darkness shows at the full blend value
    in the first frame (CEFX-BLND-001, step 2).
  - A vehicle loses its held effects when the player stops to ride it, because the server sends
    `remove_mob_effect` for each effect (EFX-NET-006).

Provenance: `source_suggested`. Kind: semantic. Confidence: high. Experiment: give the player
the effect `minecraft:darkness` for 60 seconds. Change the dimension with `/execute in`, and
record frames. In the first frame of the new dimension, the fog of darkness is at full strength.

---

## 2. The client duration

### CEFX-TCK-001: Duration between packets

- **Observer:** a player: the fog of blindness and the flicker of night vision follow the time
  that remains of the effect.
- **Inputs:** each held effect; each tick of its entity on the client (`client-entities.md`,
  CENTS-TIME-001).
- **Behavior:** in each tick of the entity, for each held effect of the entity, in this order:
  1. When the duration is more than `0`, decrease it by `1`. The infinite duration `−1` and the
     duration `0` do not change.
  2. Update the blend state (CEFX-BLND-001, step 4).
- **Postconditions:**
  - The client does not drop an effect when its duration becomes `0`. The effect stays held with
    the duration `0` until CEFX-STO-002 or CEFX-STO-003 drops it.
  - The client duration follows the duration on the server with the delay of the connection.
    Each `update_mob_effect` sets it again. A vanilla server sends one each 600 ticks
    (EFX-NET-003).
- **Edge cases:** a rule that asks if the client holds an effect is true also while the duration
  of the held effect is `0`.

Provenance: `source_suggested`. Kind: semantic. Confidence: high. Experiment: give the player the
effect `minecraft:blindness` for 3 seconds. Record frames at 240 Hz. The fog clears over the last
second, and the sky shows again only in the frame after the `remove_mob_effect` packet.

---

## 3. The blend state of darkness

### CEFX-BLND-001: Fade in and fade out of darkness

- **Observer:** a player: the fog of darkness closes in over about one second, and opens again
  over about one second before the effect ends.
- **Inputs:** a held effect of the kind `minecraft:darkness`; its client duration `d`; the blend
  flag of the packet that starts it; `pt` of the frame.
- **Behavior:** in `f32`:
  1. The target is `T = 1` when `d` is the infinite duration or `d > 22`. Else `T = 0`.
  2. When the client starts to hold the effect (CEFX-STO-001, step 5): with the blend flag set,
     `f = 0` and `f' = 0`. With the blend flag clear, `f = T` and `f' = T`, with `d` from the
     packet.
  3. When an `update_mob_effect` replaces a held effect of this kind (CEFX-STO-001, step 4), `f`
     and `f'` keep their values.
  4. In each tick of the entity, after the step of the duration (CEFX-TCK-001): set `f' = f`.
     Then, when `f ≠ T`, set `f = f + clamp(T − f, −k, k)`, with `k = 1 / 22` as `f32`.
  5. The blend value of a frame is `B = lerp(pt, f', f)`.
- **Postconditions:**
  - After a packet with the blend flag, `f` increases by `1/22` in each tick. It is `1` after 22
    ticks.
  - The fade out starts in the tick in which `d` becomes `22`. `f` then decreases by `1/22` in
    each tick, so it is near `d / 22`. In `f32`, `f` is `0` from `d = 1`.
  - When the server extends the effect during the fade out, `T` becomes `1` again, and `f` rises
    from its current value. It does not jump.
  - The amplifier does not change the blend state.
- **Edge cases:**
  - When the tick rate freezes the world (`client-entities.md`, CENTS-TIME-003), the client uses
    `pt = 1` in step 5. Thus `B = f`.
  - No rule of this document reads the blend state of another effect kind.

Provenance: `source_suggested`. Kind: semantic. Confidence: high. Experiment: give the player the
effect `minecraft:darkness` for 5 seconds with `/effect give`, in a plains biome at noon. Record
frames. The fog end moves from the render distance to 15 blocks over 22 ticks, stays, and moves
back over the last 22 ticks.

---

## 4. The night vision strength

### CEFX-NV-001: Night vision strength and flicker

- **Observer:** a player: the fog is bright with night vision, and it flickers in the last 10
  seconds of the effect.
- **Inputs:** a held effect of the kind `minecraft:night_vision`; its client duration `d`; `pt` of
  the frame.
- **Behavior:** in `f32`:
  1. When `d` is the infinite duration or `d > 200`, `N = 1`.
  2. Else `N = 0.7 + 0.3 · sin((d − pt) · π · 0.2)`.
- **Postconditions:**
  - In the last 200 ticks, `N` oscillates between `0.4` and `1` with a period of 10 ticks.
  - With `pt = 0`, `N = 0.7` at `d = 200, 195, 190, …, 0`. Thus `N` drops from `1` to `0.7` in
    the tick in which `d` becomes `200`.
  - While the client holds the effect with `d = 0`, `N` keeps the formula of step 2.
  - The amplifier does not change `N`.
- **Edge cases:**
  - The sine in step 2 can come from a table. A difference of less than `1e-4` in `N` has no
    observer.
  - When the tick rate freezes the world, the client uses `pt = 1`.

Provenance: `source_suggested`. Kind: semantic. Confidence: high. Experiment: give the player the
effect `minecraft:night_vision` for 12 seconds at midnight in a plains biome. Record frames of the
fog colour at the horizon. The colour is constant for 2 seconds, then it oscillates with a period
of half a second.

---

## 5. The camera entity

### CEFX-CAM-001: Effects that the fog reads

- **Observer:** a player in Spectator mode: the fog of the local player's effects does not show
  while the camera follows another entity.
- **Inputs:** the camera entity of the frame; the held effects of each entity.
- **Behavior:**
  1. The rules of section 6, `client-medium-fog.md`, CMFG-PRIO-001 and CMFG-LAVA-002, read the
     held effects of the camera entity in the frame.
  2. A camera entity that is not a living entity holds no effect.
- **Postconditions:**
  - When the local player spectates another entity, the effects of the local player do not
    change the fog.
  - A vanilla server does not send the effects of the spectated entity (CEFX-STO-001,
    postconditions). Thus the client normally holds no effect for it, and the fog shows no
    effect.
- **Edge cases:** the underwater vision factor `w` reads the local player, not the camera entity
  (`client-medium-fog.md`, CMFG-WATR-001).

Provenance: `source_suggested`. Kind: semantic. Confidence: high. Experiment: give the player the
effect `minecraft:blindness` with an infinite duration, and go to Spectator mode. Spectate a cow.
The fog is that of air.

---

## 6. The fog of the effects

`client-medium-fog.md`, CMFG-PRIO-001, states the order of these rules among the camera mediums.

### CEFX-FOG-001: Blindness fog distances

- **Observer:** a player: with blindness, the world is black beyond 5 blocks. The fog opens to
  the render distance in the last second of the effect.
- **Inputs:** the held effect `minecraft:blindness` of the camera entity; its client duration
  `d`; `r`.
- **Behavior:** when CMFG-PRIO-001, step 3, selects blindness, in `f32`:
  1. Let `D = 5` when `d` is the infinite duration.
  2. Else let `t = min(1, d / 20)` and `D = lerp(t, 16 · r, 5)`.
  3. `es = 0.25 · D` and `ee = D`.
  4. `se = 0.8 · D` and `ce = 0.8 · D`.
- **Postconditions:**
  - With the infinite duration or `d ≥ 20`: `es = 1.25`, `ee = 5`, `se = ce = 4`.
  - In the last 20 ticks, `D` changes linearly from `5` to `16 · r`. The client does not
    interpolate `d` with `pt`.
  - While the client holds the effect with `d = 0`: `es = 4 · r`, `ee = 16 · r` and
    `se = ce = 12.8 · r`.
  - The attribute values, the rain fog factor and the option Cloud Distance do not change these
    values. The amplifier does not change them.
  - `rs` and `re` stay those of MENU-DIST-001, step 6 (CMFG-PRIO-001, step 4).

Provenance: `source_suggested_black_box_confirmed` for the black world beyond 5 blocks and the
missing sky (`client-medium-fog.md`, CMFG-PRIO-001); `source_suggested` for the values. Kind:
semantic. Confidence: high. Experiment: give the player the effect `minecraft:blindness` with an
infinite duration in a superflat world, and stand 3.125 blocks from a white wall. The wall pixel
is the mix of half white and half black.

### CEFX-FOG-002: Darkness fog distances

- **Observer:** a player: with darkness, the fog closes to 15 blocks.
- **Inputs:** the blend value `B` of the held effect `minecraft:darkness` of the camera entity
  (CEFX-BLND-001); `r`.
- **Behavior:** when CMFG-PRIO-001, step 3, selects darkness, in `f32`:
  1. Let `D = lerp(B, 16 · r, 15)`.
  2. `es = 0.75 · D` and `ee = D`.
  3. `se = D` and `ce = D`.
- **Postconditions:**
  - With `B = 1`: `es = 11.25`, `ee = 15`, `se = ce = 15`.
  - While the client holds the effect with `B = 0`: `es = 12 · r` and `ee = se = ce = 16 · r`.
  - The pulse of darkness and the option `options.darknessEffectScale` change only the lightmap.
    They do not change a fog parameter.
  - The attribute values, the rain fog factor and the amplifier do not change these values.

Provenance: `source_suggested_black_box_confirmed` for the shorter distances under water
(`client-medium-fog.md`, CMFG-PRIO-001); `source_suggested` for the values. Kind: semantic.
Confidence: high. Experiment: give the player the effect `minecraft:darkness` with an infinite
duration, wait 30 ticks, and stand 13.125 blocks from a white wall in a superflat world at noon.
The wall pixel is the mix of half white and half black.

### CEFX-FOG-003: Effect darkness factor

- **Observer:** a player: the fog goes black with blindness and with darkness, and it comes back
  when the effect ends.
- **Inputs:** `a` of CFOG-COL-002, step 2; the held effects of the camera entity; the client
  duration `d` of blindness; the blend value `B` of darkness.
- **Behavior:** in `f32`:
  1. When the camera entity holds blindness: `a' = 1` when `d` is the infinite duration or
     `d ≥ 20`. Else `a' = max(d / 20, a)`.
  2. Else, when the camera entity holds darkness: `a' = max(B, a)`.
  3. Else `a' = a`.
  4. CFOG-COL-002, step 3, and CMFG-WATR-003, step 2, use `a'` in place of `a`. Thus the client
     multiplies each channel by `(1 − a')²` when `a' > 0`.
  5. Step 4 applies only when the camera medium is air or water (CMFG-PRIO-001, step 5).
- **Postconditions:**
  - `a' ≥ a`.
  - With blindness for 20 ticks or more, or with darkness at `B = 1`, the fog colour of air and
    of water is black.
  - In the last 20 ticks of blindness, `a'` decreases from `0.95` to `0` in steps of `0.05`.
    The client does not interpolate it with `pt`.
  - When the camera entity holds both effects, blindness gives `a'`, also when `B` is larger.
- **Edge cases:** at `y = −50` in a normal world, `a = 0.5625`. Blindness with `d = 10` then
  gives `a' = 0.5625`.

Provenance: `source_suggested_black_box_confirmed` for the black fog with blindness and darkness
(`client-medium-fog.md`, CMFG-PRIO-001); `source_suggested` for the formula. Kind: semantic.
Confidence: medium.

### CEFX-FOG-004: Night vision brightness of the fog colour

- **Observer:** a player: with night vision, the fog and the clear sky at night are bright.
- **Inputs:** the colour `C` after CEFX-FOG-003; the held effects of the camera entity; `N`
  (CEFX-NV-001).
- **Behavior:** in `f32`:
  1. When the camera medium is water, this rule does not apply. CMFG-WATR-003, steps 3 and 4,
     brighten water fog.
  2. When the camera entity does not hold night vision, or holds darkness, stop.
  3. When a channel of `C` is `0`, stop.
  4. Let `s = 1 / max(r, g, b)`. Replace each channel `c` of `C` with `lerp(N, c, c · s)`.
- **Postconditions:**
  - With `N = 1`, the brightest channel of `C` is `1`, and the ratios of the channels stay.
  - The lava fog colour has the blue channel `0`, so night vision does not change it
    (CMFG-LAVA-001). The powder snow fog colour becomes `(199, 234, 255)` with `N = 1`.
  - Step 4 cancels each darkening that multiplies all channels by one factor above `0`: the void
    darkness with `a < 1`, and the factor of CEFX-FOG-003 with `a' < 1`. With `a' = 1`, all
    channels are `0`, and `C` stays black.
  - Thus with blindness and night vision, `C` is black while `d ≥ 20`. In the tick in which `d`
    becomes `19`, `C` changes to the colour with night vision.
  - Night vision does not change `A(sky_color)` of the sky disc, the sunrise fan, the sun, the
    moon or the stars. It changes the sky only through `C`: the fog of the sky disc
    (CFOG-SKY-001, step 5), the sky occluder (CFOG-SKY-003) and the clear colour
    (CFOG-TIME-002).
- **Edge cases:** CMFG-DEV-001 does not apply. The test of step 3 is that of the game.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: at midnight in a
plains biome with `r = 12`, give the player the effect `minecraft:night_vision` with an infinite
duration. Look at the sky above the horizon. The clear colour is `(131, 147, 255)`.

---

## 7. Constants

| Constant | Value | Unit | Rule |
|----------|-------|------|------|
| blend time of darkness, in and out | 22 | ticks | CEFX-BLND-001 |
| darkness target limit | 22 | ticks | CEFX-BLND-001 |
| night vision flicker start | 200 | ticks | CEFX-NV-001 |
| night vision flicker centre, amplitude | 0.7, 0.3 | — | CEFX-NV-001 |
| night vision flicker rate | `0.2 · π` | radians per tick | CEFX-NV-001 |
| blindness fog end | 5 | blocks | CEFX-FOG-001 |
| blindness fade time | 20 | ticks | CEFX-FOG-001, CEFX-FOG-003 |
| blindness start, sky and cloud factors | 0.25, 0.8 | — | CEFX-FOG-001 |
| blindness darkness limit | 19 | ticks | CEFX-FOG-003 |
| darkness fog end | 15 | blocks | CEFX-FOG-002 |
| darkness start factor | 0.75 | — | CEFX-FOG-002 |

---

## 8. Parity tests

Unless a test states otherwise, the camera entity is the local player in Survival mode, the
camera medium is air, the dimension is the overworld of a normal world (`min_y = −64`), `y = 80`,
`r = 12` (`16 · r = 192`, `rs = 172.8`, `re = 192`), and the frame has `pt = 0`.

### CEFX-TEST-001: Held effects from packets

- **Inputs:** this sequence of packets for the local player, with ticks between them as stated.
- **Postconditions:**

  | Step | Packet or tick | Held `darkness` |
  |------|----------------|-----------------|
  | 1 | `update_mob_effect`, `darkness`, duration 200, blend flag set | `d = 200`, `f = f' = 0` |
  | 2 | 11 ticks | `d = 189`, `f = 0.5` |
  | 3 | `update_mob_effect`, `darkness`, duration 260, blend flag clear | `d = 260`, `f = 0.5` |
  | 4 | 11 ticks | `d = 249`, `f = 1` |
  | 5 | `remove_mob_effect`, `darkness` | none |
  | 6 | `update_mob_effect`, `darkness`, duration 100, blend flag clear | `d = 100`, `f = f' = 1` |
  | 7 | `respawn` | none |

- An `update_mob_effect` for an entity id that the client does not hold changes nothing.

### CEFX-TEST-002: Client duration

- **Inputs:** held effects with the durations `5` and `−1`.
- **Postconditions:** after 5 ticks, `d = 0` and `d = −1`. After 10 more ticks, `d = 0` and
  `d = −1`, and the client holds both effects.

### CEFX-TEST-003: Blend state of darkness

- **Inputs:** a held `darkness` from a packet with the blend flag set and the duration `100`.
- **Postconditions:**
  - After 1 tick: `f = 0.045455`. With `pt = 0.5`, `B = 0.022727`.
  - After 11 ticks: `f = 0.5`. After 22 ticks: `f = 1`.
  - From `f = 1`: in the tick in which `d` becomes `22`, `f = 0.954545`. `f = 0` from `d = 1`.
  - A packet without the blend flag and with the duration `22` starts `f = f' = 0`.

### CEFX-TEST-004: Night vision strength

- **Inputs:** a held `night_vision` with the client duration `d`.
- **Postconditions:**

  | `d` | `pt` | `N` |
  |-----|------|-----|
  | −1 | 0 | 1 |
  | 201 | 0 | 1 |
  | 200 | 0 | 0.7 |
  | 199 | 0 | 0.5237 |
  | 198 | 0 | 0.4147 |
  | 197 | 0.5 | 0.4573 |
  | 194 | 0 | 0.8763 |
  | 193 | 0 | 0.9853 |
  | 0 | 0.5 | 0.6073 |

### CEFX-TEST-005: Blindness fog

- **Inputs:** a held `blindness` with the client duration `d`.
- **Postconditions:**

  | `d` | `D` | `es` | `ee` | `se = ce` | `a'` |
  |-----|-----|------|------|-----------|------|
  | −1 | 5 | 1.25 | 5 | 4 | 1 |
  | 20 | 5 | 1.25 | 5 | 4 | 1 |
  | 19 | 14.35 | 3.5875 | 14.35 | 11.48 | 0.95 |
  | 10 | 98.5 | 24.625 | 98.5 | 78.8 | 0.5 |
  | 0 | 192 | 48 | 192 | 153.6 | 0 |

  - With `d ≥ 20`: a point at `ds = 3.125` has `v = 0.5`. `C = (0, 0, 0)`.
  - With `d = 10`: a point at `ds = 61.5625` has `v = 0.5`. At noon, the base colour of
    CFOG-TEST-001 gives `C = (45, 52, 64)`.
  - With `d = 10` at `y = −50`: `a' = 0.5625`, and the base colour of CFOG-TEST-001 gives
    `C = (35, 40, 49)`.

### CEFX-TEST-006: Darkness fog

- **Inputs:** a held `darkness` with the blend value `B`.
- **Postconditions:**

  | `B` | `es` | `ee` | `se = ce` | `a'` |
  |-----|------|------|-----------|------|
  | 1 | 11.25 | 15 | 15 | 1 |
  | 0.5 | 77.625 | 103.5 | 103.5 | 0.5 |
  | 0 | 144 | 192 | 192 | 0 |

  - With `B = 1`: a point at `ds = 13.125` has `v = 0.5`.
  - With `B = 0.5` at noon, the base colour of CFOG-TEST-001 gives `C = (45, 52, 64)`.
  - With `B = 0`: a point at `ds = 168` has `ve = 0.5`, `vr = 0` and `v = 0.5`.
  - With darkness and blindness at `d = 10`: the distances and `a'` are those of blindness.

### CEFX-TEST-007: Night vision colour

- **Inputs:** a held `night_vision`.
- **Postconditions:**
  - At midnight (CFOG-TEST-003, `C = (10, 11, 19)` without the effect): with `N = 1`,
    `C = (0.513373, 0.577536, 1)`, the bytes `(131, 147, 255)`. With `N = 0.7`, the bytes
    `(95, 106, 184)`.
  - Camera medium powder snow, `N = 1`: `C = (0.779412, 0.916667, 1)`, the bytes
    `(199, 234, 255)`.
  - Camera medium lava, `N = 1`: `C = (153, 25, 0)`.
  - Camera medium water: `C` is that of CMFG-WATR-003 without the effect.
  - With darkness also held: `C` is that without night vision.
  - With blindness at `d = 10` at noon, `N = 1`: `C = (181, 209, 255)`, as without blindness.
    With blindness at `d ≥ 20`: `C = (0, 0, 0)`.

---

## 9. Intentional deviations

None.

---

## 10. Unresolved

None.
