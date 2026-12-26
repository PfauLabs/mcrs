# Weather cycles and lightning strikes: behavioural specification

Version: see `assets/minecraft/version.json`.

This document specifies the server weather cycle, game rules, dimension gating, sleeping reset,
persistent save fields, weather network packets, lightning strike targeting, lightning rod
attraction and copper cleaning, fire placement, and entity strike effects. It does not prescribe
an implementation architecture.

## 0. Conventions

### 0.1 Terms

- **Weather state**: five world-global values stored together: `clear_weather_time` (int),
  `rain_time` (int), `thunder_time` (int), `raining` (bool), and `thundering` (bool).
- **Rain level**, **thunder level**: two per-dimension floats in `[0, 1]` that ramp toward the
  weather state flags.
- **Effective thunder level**: `lerp(a, prev_thunder_level, thunder_level) * rain_level(a)` at
  interpolation factor `a` in `[0, 1]`.
- **Weather dimension**: a dimension whose dimension type has sky light, has no ceiling, and whose
  dimension identifier is not `minecraft:the_end`.
- **Motion-blocking heightmap**: `MOTION_BLOCKING`, as `heightmap.md` HM-001 and HM-002 define it.
- **World-surface heightmap**: `WORLD_SURFACE`, as `heightmap.md` HM-001 and HM-002 define it.
- **Visual-only bolt**: a `minecraft:lightning_bolt` that spawns no fire and does not strike
  entities.
- **Strike position**: the block coordinates `(floor(x), floor(y - 1e-6), floor(z))` of a bolt at
  `(x, y, z)`.
- **Remaining fire duration**: the entity's remaining ticks on fire (when not burning, `0` for
  non-player entities and `-20` for players per `environment-damage.md` ENV-FIR-005; negative
  values count up toward `0` as the ignition grace period before catching fire).
- **Uniform inclusive `[a, b]`**: each integer from `a` through `b` has equal probability.

### 0.2 Related specifications

- `command-weather.md` CMD-W-001 through CMD-W-003 specify `/weather clear` and the basic tick
  structure.
- `persistence.md` SAVE-DATA-001 specifies the `data/minecraft/weather.dat` saved data file.
- `environment-attributes.md` ENVA-LAYER-005 specifies how rain level and thunder level modify
  dimension attributes.
- `entity-damage.md` DMG-HIT-003 specifies the living entity damage cooldown.
- `client-precipitation.md` specifies client precipitation visuals, bolt geometry, sky flash, and
  thunder sounds.
- Cross-reference note: client time and weather sky/HUD behavior are specified separately outside
  this document once that sibling specification merges into the main branch.

### 0.3 Provenance and ID prefixes

The provenance labels of `registry.md`, section 0.3, apply. The rule kinds of `README.md`, section
"Semantics, not accidents", apply.

| Prefix | Subject |
|--------|---------|
| `WTH-CYC` | duration ranges, cycle transitions, level ramps, and thresholds |
| `WTH-RULE` | game rules, dimension gating, and sleep skip |
| `WTH-SAVE` | saved data file and migration notes |
| `WTH-NET` | network packets for weather and lightning |
| `WTH-STR` | lightning strike probability, targeting, and skeleton trap spawn |
| `WTH-ROD` | lightning rod attraction, activation, and copper de-oxidation |
| `WTH-FIRE` | fire placement on lightning strikes |
| `WTH-ENT` | entity strike damage, ignition, conversions, and immunities |
| `WTH-EXP` | planned black-box experiments |

### 0.4 Verified packet and registry IDs

The IDs below come from `assets/mcrs/reports/packets.json` and
`assets/mcrs/reports/registries.json`.

| Kind | Identifier | Protocol ID |
|------|------------|-------------|
| Play clientbound packet | `minecraft:add_entity` | 1 |
| Play clientbound packet | `minecraft:game_event` | 40 |
| Play clientbound packet | `minecraft:level_event` | 48 |
| Game rule | `minecraft:advance_weather` | 1 |
| Game rule | `minecraft:fire_spread_radius_around_player` | 13 |
| Game rule | `minecraft:max_snow_accumulation_height` | 28 |
| Game rule | `minecraft:spawn_mobs` | 47 |
| Entity type | `minecraft:lightning_bolt` | 80 |
| Entity type | `minecraft:skeleton_horse` | 121 |
| Entity type | `minecraft:creeper` | 32 |
| Entity type | `minecraft:mooshroom` | 89 |
| Entity type | `minecraft:pig` | 103 |
| Entity type | `minecraft:villager` | 145 |
| Entity type | `minecraft:witch` | 150 |
| Entity type | `minecraft:zombified_piglin` | 160 |

---

## 1. Weather cycle and levels

### WTH-CYC-001: Duration ranges and initial state

- **Observer:** a player or server operator who observes weather durations across multiple cycles.
- **Inputs:** a new world or a weather state transition.
- **Behavior:**
  1. A new world initializes all five weather state values to `0` / `false`.
  2. Duration draws use uniform inclusive distributions in ticks:
     - Clear rain delay: `[12000, 180000]`.
     - Rain duration: `[12000, 24000]`.
     - Clear thunder delay: `[12000, 180000]`.
     - Thunder duration: `[3600, 15600]`.
  3. On load, if `raining` is true, initialize `rain_level = 1.0`. If `thundering` is also true,
     initialize `thunder_level = 1.0`. Otherwise leave levels at `0.0`.
- **Postconditions:** on the first advancing tick of a fresh world, `rain_time` and `thunder_time`
  are both drawn from `[12000, 180000]`.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: WTH-EXP-001.

### WTH-CYC-002: Tick transitions

- **Observer:** a player who observes weather start, stop, and thunder changes over time.
- **Inputs:** the weather state, `minecraft:advance_weather`, and the current tick of a weather
  dimension.
- **Behavior:** run once per server tick when the tick rate runs normally and
  `minecraft:advance_weather` is true:
  1. If `clear_weather_time > 0`:
     - Decrement `clear_weather_time` by `1`.
     - Set `thunder_time` to `0` if `thundering` was true, otherwise `1`.
     - Set `rain_time` to `0` if `raining` was true, otherwise `1`.
     - Set `thundering = false` and `raining = false`.
  2. Otherwise (`clear_weather_time <= 0`):
     - If `thunder_time > 0`: decrement `thunder_time`; when it reaches `0`, invert `thundering`.
     - Else draw `thunder_time` from the thunder duration range if `thundering` is true, or the
       clear thunder delay range if `thundering` is false.
     - If `rain_time > 0`: decrement `rain_time`; when it reaches `0`, invert `raining`.
     - Else draw `rain_time` from the rain duration range if `raining` is true, or the clear rain
       delay range if `raining` is false.
- **Postconditions:** when `clear_weather_time` reaches `0`, rain and thunder timers resume
  independently on the next tick.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: WTH-EXP-001.

### WTH-CYC-003: Level ramp and active thresholds

- **Observer:** a player or command reading sky darkness, rain, or thunder state.
- **Inputs:** weather state flags `raining` and `thundering`, and previous tick levels.
- **Behavior:**
  1. In every tick of a weather dimension when the tick rate runs normally, store previous levels,
     then step each level by `0.01`:
     - Add `0.01` to `thunder_level` when `thundering` is true; subtract `0.01` when false.
     - Add `0.01` to `rain_level` when `raining` is true; subtract `0.01` when false.
     - Clamp both `rain_level` and `thunder_level` to `[0.0, 1.0]`.
  2. Step 1 executes even when `minecraft:advance_weather` is false.
  3. The dimension counts as raining when it is a weather dimension and `rain_level > 0.2`.
  4. The dimension counts as thundering when it is a weather dimension and the effective thunder
     level at `a = 1.0` (`thunder_level * rain_level`) is greater than `0.9`.
- **Postconditions:** under IEEE-754 binary32 arithmetic, ramping by `0.01` from `0.0` reaches
  `0.99999934` after `100` ticks and clamps to `1.0` on tick `101`; ramping from `1.0` reaches
  `0.00000067` after `100` ticks and clamps to `0.0` on tick `101`. Thunder does not count as active
  unless rain is also high enough that `thunder_level * rain_level > 0.9`.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: WTH-EXP-002.

### WTH-CYC-004: Weather command parameter mapping

- **Observer:** an operator who runs `/weather rain` or `/weather thunder`.
- **Inputs:** command form and optional duration `d` in ticks.
- **Behavior:**
  1. `/weather rain` sets `clear_weather_time = 0`, `rain_time = d`, `thunder_time = d`,
     `raining = true`, and `thundering = false`. When omitted, `d` draws from `[12000, 24000]`.
  2. `/weather thunder` sets `clear_weather_time = 0`, `rain_time = d`, `thunder_time = d`,
     `raining = true`, and `thundering = true`. When omitted, `d` draws from `[3600, 15600]`.
  3. `/weather clear` follows `command-weather.md` CMD-W-002.
- **Postconditions:** all three command forms update the same global weather state.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: WTH-EXP-002.

---

## 2. Game rules, dimension gating, and sleeping

### WTH-RULE-001: Game rules and dimension gate

- **Observer:** a player or operator in different dimensions or with modified game rules.
- **Inputs:** game rule values and dimension type properties.
- **Behavior:**
  1. `minecraft:advance_weather` (boolean, default `true`) gates WTH-CYC-002 and sleep reset
     (WTH-RULE-002). It does not gate the `0.01` level ramp (WTH-CYC-003).
  2. Weather progression, level ramping, rain checks, and thunder checks occur only in a weather
     dimension (has sky light, has no ceiling, and is not `minecraft:the_end`).
- **Postconditions:** the Nether and the End do not rain, thunder, or accumulate weather ticks.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: WTH-EXP-002.

### WTH-RULE-002: Sleep skip weather reset

- **Observer:** players who sleep together through rain or a thunderstorm.
- **Inputs:** sleeping players meeting `minecraft:players_sleeping_percentage`,
  `minecraft:advance_weather`, and dimension raining state.
- **Behavior:**
  1. After the sleep check wakes all players, if `minecraft:advance_weather` is true and the
     dimension counts as raining, reset weather by setting `rain_time = 0`, `raining = false`,
     `thunder_time = 0`, and `thundering = false`.
  2. Do not modify `clear_weather_time`.
- **Postconditions:** rain and thunder ramp down to `0.0` over the next `101` ticks (WTH-CYC-003)
  and fresh clear delays draw on the next tick.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: WTH-EXP-003.

---

## 3. Persistence

### WTH-SAVE-001: World weather save data

- **Observer:** a world save inspection tool or server restart across weather states.
- **Inputs:** the five weather state fields.
- **Behavior:**
  1. Persist the weather state in `<save>/data/minecraft/weather.dat` as specified in
     `persistence.md` SAVE-DATA-001, not in `level.dat`.
  2. Store all five required keys: `clear_weather_time` (int), `rain_time` (int), `thunder_time`
     (int), `raining` (byte), and `thundering` (byte).
  3. On load from a save missing the file or a required key, fall back to all defaults (`0` /
     `false`).
- **Postconditions:** weather timers and flags survive server restarts. (Legacy saves stored
  camelCase keys in `level.dat`; migration paths are outside `persistence.md`.)

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: WTH-EXP-004.

---

## 4. Network packets

### WTH-NET-001: Weather `minecraft:game_event` packets

- **Observer:** the vanilla client on the wire.
- **Inputs:** previous and current rain/thunder levels, raining state change, and joining players.
- **Behavior:** encode `minecraft:game_event` (play clientbound ID 40) with a 1-byte event ID
  (`0..=13`, decoded as signed `i8` in `mcrs_minecraft_protocol_clientbound`) followed by f32
  parameter:

| Event ID | Meaning | Parameter |
|----------|---------|-----------|
| `1` | Start raining | `0.0` (client sets rain level to `0.0`) |
| `2` | Stop raining | `0.0` (client sets rain level to `1.0`) |
| `7` | Rain level change | `rain_level` |
| `8` | Thunder level change | `thunder_level` (tick) or effective thunder level (join/respawn) |

  1. Each tick when `prev_rain_level != rain_level`, send event `7` to players in that dimension.
  2. Each tick when `prev_thunder_level != thunder_level`, send event `8` to players in that
     dimension.
  3. When the raining threshold state (`rain_level > 0.2`) flips:
     - Send event `2` (if it stopped) or event `1` (if it started) to all players in all
       dimensions.
     - Then send event `7` (`rain_level`) and event `8` (`thunder_level`) to all players in all
       dimensions.
  4. When a player joins or respawns into a dimension that counts as raining, send event `1`
     (`0.0`), event `7` (`rain_level`), and event `8` (`thunder_level * rain_level`).
- **Postconditions:** event `1` and event `2` have inverted client resets that the immediately
  following event `7` corrects. For event `8`, join and respawn send the multiplied effective
  thunder level (`thunder_level * rain_level`), whereas tick updates and threshold flips send raw
  `thunder_level`; for example, when `rain_level = 0.5` and `thunder_level = 0.8`, join sends `0.4`
  while a tick update sends `0.8`.

Provenance: `source_suggested`. Kind: wire. Confidence: medium. Experiment: WTH-EXP-005.

### WTH-NET-002: Lightning entity and level event packets

- **Observer:** the vanilla client on the wire during a lightning strike.
- **Inputs:** spawned bolt entity, lightning rod strike, or copper de-oxidation step.
- **Behavior:**
  1. Spawn each `minecraft:lightning_bolt` (entity type ID 80) via `minecraft:add_entity` (ID 1)
     to players within `16` chunks (`256` blocks). Send no periodic position updates.
  2. Emit `minecraft:level_event` (ID 48) with event ID `3002`:
     - On a lightning rod strike, set `data` to the rod facing axis ordinal (`0` = X, `1` = Y,
       `2` = Z); the client emits `10` to `19` `minecraft:electric_spark` particles along the axis.
     - On each copper de-oxidation step, set `data` to `-1`; the client emits `3` to `5`
       `minecraft:electric_spark` particles on block faces.
- **Postconditions:** clients receive the bolt spawn packet once and trigger visual/audio effects
  locally.

Provenance: `source_suggested`. Kind: wire. Confidence: medium. Experiment: WTH-EXP-005.

---

## 5. Lightning strike selection

### WTH-STR-001: Per-chunk strike probability and spawn

- **Observer:** a player watching natural lightning strikes during a thunderstorm.
- **Inputs:** each chunk inside entity-ticking range, `is_raining`, `is_thundering`, and
  `minecraft:spawn_mobs`.
- **Behavior:**
  1. Each tick when the tick rate runs normally, for each chunk in entity-ticking range, if both
     `is_raining` and `is_thundering` are true, roll a uniform integer in `[0, 99999]`.
  2. Only on `0` (probability `1 / 100000`), pick random local `(x, z)` uniformly in `[0, 15]^2`
     and resolve `target` using WTH-STR-002.
  3. Proceed only when `target` counts as raining at that position: dimension is a weather
     dimension, `rain_level > 0.2`, `target` can see the sky, `MOTION_BLOCKING(target) <= target.y`,
     and biome precipitation at `target` is `rain`.
  4. Set `is_trap = true` only when all three hold:
     - `minecraft:spawn_mobs` is true.
     - A uniform double in `[0, 1)` is less than `effective_difficulty * 0.01`.
     - The block directly below `target` is not in tag `#minecraft:lightning_rods`.
  5. If `is_trap` is true, spawn a `minecraft:skeleton_horse` at `(target.x, target.y, target.z)`
     with `trap = true` and `age = 0`.
  6. Spawn a `minecraft:lightning_bolt` at `(target.x + 0.5, target.y, target.z + 0.5)` with
     `visual_only = is_trap`.
- **Postconditions:** snow biomes and dry biomes never take natural lightning strikes. Trap bolts
  do not burn entities or start fires.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: WTH-EXP-006.

### WTH-STR-002: Target column resolution

- **Observer:** a player observing where lightning lands near rods or living entities.
- **Inputs:** candidate `(x, z)` block column.
- **Behavior:**
  1. Let `center` be the `MOTION_BLOCKING` position of `(x, z)`.
  2. Search for the closest exposed lightning rod using WTH-ROD-001. If found, return
     `rod_pos + (0, 1, 0)`.
  3. Otherwise search alive living entities that can see the sky inside the box from
     `(center.x - 3, center.y - 3, center.z - 3)` to `(center.x + 4, max_y + 4, center.z + 4)`.
     If at least one entity matches, choose one uniformly and return its block position.
  4. Otherwise, if `center.y == min_y - 1`, raise `center` by `2` blocks on Y; then return
     `center`.
- **Postconditions:** exposed lightning rods take priority over living entities, which take priority
  over bare terrain.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: WTH-EXP-006.

### WTH-STR-003: Skeleton horse trap lifecycle

- **Observer:** a player approaching a trapped skeleton horse.
- **Inputs:** a `minecraft:skeleton_horse` with `trap = true`.
- **Behavior:**
  1. If not persistent and `trap_time` reaches `18000` ticks, discard the horse.
  2. When an alive player comes within `10.0` blocks:
     - Clear `trap`, set `tamed = true`, set `age = 0`.
     - Spawn a visual-only `minecraft:lightning_bolt` at the horse position.
     - Mount a skeleton on the trap horse and spawn 3 additional skeleton horses, each with a
       skeleton rider and horizontal velocity offsets drawn from a triangle distribution with
       parameter `1.1485`.
- **Postconditions:** approaching a trap spawns four armed skeleton horsemen accompanied by a
  visual-only strike.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: WTH-EXP-006.

---

## 6. Lightning rods and copper de-oxidation

### WTH-ROD-001: Attraction range and eligibility

- **Observer:** a player building lightning rods to protect structures.
- **Inputs:** candidate `center` block position.
- **Behavior:**
  1. Search for the closest lightning rod point-of-interest within radius `128` blocks of `center`.
  2. Accept only rods whose `y` equals `WORLD_SURFACE(x, z) - 1` (highest block in their column).
  3. Eligible blocks are all eight entries of `#minecraft:lightning_rods` (`lightning_rod`,
     `exposed_lightning_rod`, `weathered_lightning_rod`, `oxidized_lightning_rod`, and their four
     `waxed_` variants).
- **Postconditions:** a lightning rod covered by any non-air block does not attract strikes.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: WTH-EXP-007.

### WTH-ROD-002: Redstone pulse and ambient sparks

- **Observer:** a player wiring redstone to a lightning rod or watching a rod during a storm.
- **Inputs:** struck rod block state and block position `pos`.
- **Behavior:**
  1. On server tick `life == 2` of a bolt, if the block at the bolt strike position is a lightning
     rod:
     - Set `powered = true`.
     - Update neighbors around the block adjacent to `pos` in the direction opposite to `facing`.
     - Schedule a block tick in `8` ticks that sets `powered = false` and updates those neighbors
       again.
     - Emit level event `3002` with `data` equal to the axis index of `facing` (`0` = X, `1` = Y,
       `2` = Z).
  2. A powered lightning rod outputs signal strength `15` (and direct signal `15` in direction
     `facing`); unpowered rods output `0`.
  3. During thunderstorms, an un-struck rod at `y == WORLD_SURFACE(x, z) - 1` emits `1` to `2`
     `minecraft:electric_spark` particles along its axis on client animate ticks when
     `rand_int(0..=199) <= game_time % 200`.
- **Postconditions:** every strike produces an 8-tick strength-15 redstone pulse and an axis spark
  burst.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: WTH-EXP-007.

### WTH-ROD-003: Copper de-oxidation walk

- **Observer:** a player watching oxidized copper near a lightning strike.
- **Inputs:** bolt strike position `struck_pos`.
- **Behavior:**
  1. On server tick `life == 2`, check whether the block at `struck_pos` is an unwaxed weathering
     copper block or a waxed block (has a honeycomb wax-off result). If neither, stop.
  2. If it is unwaxed weathering copper, reset `struck_pos` to its unaffected stage.
  3. Perform `rand_int(0..=2) + 3` (`3` to `5`) random walks starting from `struck_pos`.
  4. Each walk chooses `rand_int(0..=7) + 1` (`1` to `8`) steps. Each step examines up to `10`
     random positions in the `3 × 3 × 3` cube centered on the current position:
     - For the first unwaxed weathering copper block found, step it down one oxidation stage, emit
       level event `3002` with `data = -1`, move the walk cursor there, and continue.
     - If none of the `10` positions holds unwaxed weathering copper, terminate that walk.
- **Postconditions:** waxed struck blocks do not lose wax themselves, yet they still trigger
  de-oxidation walks onto nearby unwaxed copper.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: WTH-EXP-007.

---

## 7. Fire placement

### WTH-FIRE-001: Fire placement rules

- **Observer:** a player observing fires ignited by lightning bolts.
- **Inputs:** bolt `visual_only` flag, world difficulty, `minecraft:fire_spread_radius_around_player`,
  bolt block position `pos`, and bolt `life`.
- **Behavior:**
  1. If `visual_only` is true, place no fire.
  2. If `minecraft:fire_spread_radius_around_player` is not `-1` and no player lies within that
     radius of `pos`, place no fire.
  3. On server tick `life == 2`, when difficulty is `normal` or `hard`, attempt fire placement at
     `pos` and at `4` additional random offsets in `[-1, 1]^3`.
  4. On each subsequent flash reset (`life = 1`), attempt fire placement at `pos` only (regardless
     of difficulty check on the initial tick).
  5. Place fire at a candidate position `p` only when the block at `p` is air and the resulting
     fire state can survive there:
     - Use `minecraft:soul_fire` if the block below `p` is in `#minecraft:soul_fire_base_blocks`.
     - Otherwise use `minecraft:fire`, which survives when the block below has a sturdy top face or
       at least one adjacent block can burn.
- **Postconditions:** Peaceful and Easy difficulties skip the initial `life == 2` fire batch.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: WTH-EXP-008.

---

## 8. Entity strike rules

### WTH-ENT-001: Strike box, default damage, and ignition

- **Observer:** a player or entity caught near a lightning strike.
- **Inputs:** non-visual-only bolt position `(x, y, z)` and bolt `life`.
- **Behavior:**
  1. On every server tick while `life >= 0`, collect all alive entities inside the box from
     `(x - 3, y - 3, z - 3)` to `(x + 3, y + 9, z + 3)`.
  2. Unless overridden by WTH-ENT-002, for each collected entity:
     - Add `1` to the entity's remaining fire duration.
     - If the remaining fire duration equals `0` after the increment (it was `-1` before the
       strike), ignite for `8.0` seconds (`160` ticks).
     - Apply `5.0` damage of type `minecraft:lightning_bolt` (exhaustion `0.1`, message id
       `lightningBolt`).
  3. Standard living entity damage cooldown (`entity-damage.md` DMG-HIT-003) governs repeated hits
     across bolt ticks; lightning adds no separate invulnerability timer.
  4. The bolt entity itself accepts no server damage, stores no save data, and discards on the
     server when `life < 0` and `flashes == 0`.
- **Postconditions:** lightning hits entities in a `6 × 12 × 6` box extending upward from `y - 3`
  to `y + 9`. A non-player entity idling at `0` increments to `1` and burns briefly without
  triggering the `160`-tick ignition; a player idling at `-20` increments to `-19` and does not
  ignite unless its remaining fire duration was `-1` before the strike.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: WTH-EXP-008.

### WTH-ENT-002: Species conversions and overrides

- **Observer:** a player striking specific mobs with lightning.
- **Inputs:** struck entity type, world difficulty, and bolt UUID.
- **Behavior:**

| Entity type | Effect on strike |
|-------------|------------------|
| `minecraft:pig` | If difficulty is not `peaceful`, converts to `minecraft:zombified_piglin` with default equipment and persistence required. Falls back to WTH-ENT-001 on `peaceful` or failed conversion. |
| `minecraft:villager` | If difficulty is not `peaceful`, converts to `minecraft:witch` with finalized conversion spawn, persistence required, and released POIs. Falls back to WTH-ENT-001 on `peaceful` or failed conversion. |
| `minecraft:creeper` | Runs WTH-ENT-001, then sets charged state to `true`. |
| `minecraft:mooshroom` | If bolt UUID differs from last recorded bolt UUID, toggles variant between `red` and `brown`, records bolt UUID, and plays `minecraft:entity.mooshroom.convert` (volume `2.0`, pitch `1.0`). Skips WTH-ENT-001. |
| `minecraft:copper_golem` | Runs WTH-ENT-001, then if bolt UUID differs from last recorded bolt UUID, records it and reduces oxidation by one stage when unwaxed and not unaffected. |
| `minecraft:turtle` | Deals maximum finite 32-bit float `minecraft:lightning_bolt` damage; skips ignition. |
| `minecraft:armor_stand` | No effect. |
| Block-attached entities (paintings, item frames) | No effect. |

- **Postconditions:** one bolt toggles a mooshroom or cleans a copper golem at most once even though
  the bolt ticks for multiple `life >= 0` ticks.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium. Experiment: WTH-EXP-008.

---

## 9. Experiments

- **WTH-EXP-001:** Run a headless server with `minecraft:advance_weather` true from a new save.
  Record `rain_time`, `thunder_time`, `raining`, and `thundering` across state flips. Confirm
  bounds match WTH-CYC-001 and WTH-CYC-002.
- **WTH-EXP-002:** Set `minecraft:advance_weather` to false during rain, run `/weather clear`, and
  sample `rain_level` and `thunder_level` each tick. Verify levels still ramp by `0.01` per tick
  and verify the Nether and the End ignore weather.
- **WTH-EXP-003:** Start a thunderstorm, sleep through the night with `minecraft:advance_weather`
  true, and repeat with `minecraft:advance_weather` false. Confirm weather resets only when the
  rule is true and `clear_weather_time` is unchanged.
- **WTH-EXP-004:** Set custom weather timers, save and stop the server, inspect
  `<save>/data/minecraft/weather.dat`, and restart. Confirm exact round-trip of all five keys.
- **WTH-EXP-005:** Capture play clientbound packets during weather transitions, join/respawn in
  rain, and a lightning rod strike. Confirm `minecraft:game_event` (40) event IDs `1`, `2`, `7`,
  `8`, `minecraft:add_entity` (1), and `minecraft:level_event` (48) event `3002`.
- **WTH-EXP-006:** Create a thunderstorm with exposed lightning rods and mobs nearby. Verify rod
  redirection within 128 blocks, covered rods ignored, sky-exposed mob selection, and skeleton horse
  trap activation at 10 blocks.
- **WTH-EXP-007:** Place oxidized and waxed copper around a struck lightning rod. Verify the 8-tick
  strength-15 redstone pulse, event `3002` spark counts, and de-oxidation walk behavior.
- **WTH-EXP-008:** Strike pigs, villagers, creepers, mooshrooms, copper golems, turtles, and armor
  stands on `peaceful`, `easy`, `normal`, and `hard`. Verify fire placement counts, conversions,
  UUID deduplication, damage, and immunities.

---

## 10. Unresolved

- **U1.** In WTH-NET-001 step 3, the server sends event IDs `1`, `2`, `7`, and `8` to players in all
  dimensions (not only the weather dimension) when the raining threshold flips. Confirm whether
  multi-dimension clients depend on that global broadcast.
- **U2.** In WTH-FIRE-001 step 4, subsequent flash resets call the fire placement routine for the
  bolt block position without re-checking difficulty. Confirm on `peaceful` and `easy` against
  the vanilla game whether a second flash can place fire.
- **U3.** Confirm exact `entity-damage` / advancement interactions (for example
  `channeled_lightning` and `lightning_strike` advancement triggers), which are outside this
  specification.
- **U4.** `weather-cycles.md` WTH-NET-001 (and `dimension-change.md`) describe `game_event` ID `1`
  as start raining and ID `2` as stop raining, whereas
  `crates/data/protocol/mcrs_minecraft_protocol_clientbound/src/game_event.rs` names ID `1`
  `EndRaining` and ID `2` `BeginRaining`. Confirm on the wire with `WTH-EXP-005` before changing
  either side.
