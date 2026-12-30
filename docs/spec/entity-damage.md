# Entity damage: health, damage and death

Version: see `assets/minecraft/version.json`.

This document states the health of a living entity, the damage that it takes, and its death. It
states one procedure for each hit, the reductions of the damage, the cooldown after a hit, and the
death state. It states three sources of damage completely: a fall, a step on a magma block and a
crowd. Other sources use the same procedure with their own damage type. The procedure is the same
for a player and for a mob. Section 10 states the rules that apply only to a player.

The rules come from the reference implementation. Experiments on a vanilla server confirm the
numeric rules and the packets (section 15).

## 0. Conventions

### 0.1 Terms

- **Server**, **client**, **tick**, **entity**, **living entity**, **server-simulated entity**,
  **fall distance**, **effect position**, **step action**, **fall action**, **crowd damage**:
  `entity-physics.md`, section 0.1, defines these terms.
- **Base entity tick**, **block effects step**, **shift key state**, **f32**, **f64**, **widen**,
  **corpus**, **data pack**: the same section defines these terms.
- **Order key**: the UUID of an entity, as PHY-CMP-013 defines it.
- **Writer key**: as PHY-CMP-017 defines it.
- **Pass**: the order-independent tick of the entities of `entity-physics.md`, section 11.4. Each
  entity reads the other entities at their state from the start of the tick.
- **Sorted queue**, **apply step**: `entity-physics.md`, section 0.1, defines these terms. In this
  document, the entries of the sorted queue are hits.
- **Packet phase**: `entity-physics.md`, section 0.1, defines this term. In it, the server handles
  the packets of the clients one after the other, before the pass (PHY-ORD-018).
- **Health**: an f32 value of a living entity, from 0 to the max health.
- **Max health**: the value of the attribute `max_health` of the entity, converted to f32.
- **Damage type**: an entry of the data-pack registry `minecraft:damage_type`.
- **Damage tag**: a tag of the registry `minecraft:damage_type`, for example
  `#minecraft:bypasses_armor`. A damage type "has" a tag when the tag contains the type.
- **Damage source**: the cause of one hit. Section 2 states its parts.
- **Causing entity**, **direct entity**, **source position**: the three optional parts of a damage
  source (DMG-SRC-001).
- **Hit**: one call of the hit procedure of section 3, with a damage source and an amount.
- **Amount**: the f32 damage that a hit asks for, before the cooldown and the reductions.
- **Damage cooldown**: an integer counter of a living entity (DMG-HIT-003).
- **Last amount**: the f32 amount of the last hit that the cooldown accepted.
- **Full hit**: a hit that the cooldown accepts with the whole amount (DMG-HIT-003).
- **Partial hit**: a hit inside the cooldown that applies only the part of the amount above the
  last amount (DMG-HIT-003).
- **Rejected hit**: a hit that changes no health, for example a hit on an immune entity.
- **Applied damage**: the damage after the reductions of section 4, before absorption.
- **Hurt time**: an integer counter of a living entity (DMG-HIT-003). The data name is `HurtTime`.
- **Absorption**: an f32 value of a living entity (DMG-RED-004). The data name is
  `AbsorptionAmount`.
- **Armor value**: the value of the attribute `armor`, rounded down to an integer.
- **Armor toughness**: the value of the attribute `armor_toughness`, converted to f32.
- **Fire-immune**: a property of an entity (DMG-ATT-004).
- **Dying state**: the state of a living entity whose health is 0 or that died (section 8).
- **Death time**: an integer counter of an entity in the dying state. The data name is
  `DeathTime`.
- **Alive**: a living entity is alive when it is not removed and its health is more than 0.
- **Idle time**: as `entity-ai-timing.md`, section 0.1, defines it.
- **Crowd**: a set of living entities that the count of PHY-PSH-007 joins. Each entity of the set
  is a candidate of another entity of the set.
- **Fall multiplier**: the f32 factor that the fall action of a block gives to the fall damage
  (DMG-FALL-004).
- **Tracking players**: the players to which the server sends the updates of an entity, as the
  replication of the entity states them.

### 0.2 Provenance

The labels are those of `entity-physics.md`, section 0.2.
Each rule states its kind and its confidence, for example
`(black_box_confirmed, semantic, confidence: high)`. The kinds are those of `docs/spec/README.md`.
A new or revised rule states them on its provenance line, as `docs/spec/README.md` requires.

### 0.3 ID prefix

Each rule has an ID with the prefix `DMG`. The second part names the section.

| Prefix | Subject |
|--------|---------|
| `DMG-ATT` | health and the attributes of damage |
| `DMG-SRC` | the damage source |
| `DMG-HIT` | the hit procedure and the cooldown |
| `DMG-SHD` | the shield step |
| `DMG-RED` | the reductions of the damage |
| `DMG-FALL` | fall damage |
| `DMG-HOT` | the damage of a magma block |
| `DMG-CRW` | crowd damage |
| `DMG-DTH` | death |
| `DMG-NET` | the packets that a client sees |
| `DMG-PLR` | rules for a player only |
| `DMG-ORD` | the place of damage in a tick |
| `DMG-DEV` | intentional deviations |

### 0.4 Scope

This document states:

- the health, the max health and the attributes that damage reads;
- the damage source, and the procedure of one hit with its cooldown;
- the reductions by armor, by the effect `resistance` and by absorption;
- the damage types `fall`, `hot_floor` and `cramming`, with their sources;
- the death state, the death time, the removal and the death event;
- the packets of damage, health, death and removal;
- the place of each hit in the tick, in vanilla and in the order-independent pass.

Section 12 lists the subjects that are out of scope, with the reason for each.

### 0.5 Artefacts cited

- The corpus: the damage types `assets/minecraft/damage_type/<type>.json`, the damage tags
  `assets/minecraft/tags/damage_type/<tag>.json` and the entity type tag
  `assets/minecraft/tags/entity_type/fall_damage_immune.json`. Section 0.6 lists the members that
  this document uses.
- `assets/mcrs/reports/packets.json`: the packet ids of section 9.
- The type artefact
  `crates/render/model/mcrs_minecraft_block_model/tests/fixtures/vanilla/entity_types.json`: the
  field `fire_immune` of each entity type.
- The game rules `max_entity_cramming` (default 24), `fall_damage` and `fire_damage`.

### 0.6 Damage tags of the three types

The corpus gives these values. The list holds only the tags that a rule of this document reads.

| Damage type | Tags |
|-------------|------|
| `fall` | `bypasses_armor`, `is_fall`, `no_knockback` |
| `hot_floor` | `is_fire`, `no_knockback` |
| `cramming` | `bypasses_armor`, `no_knockback` |
| `player_attack` | `is_player_attack` |

The tag `bypasses_cooldown` contains only `generic_kill`. The tag `no_impact` contains only `drown`.

## 1. Health and attributes

**DMG-ATT-001** (`black_box_confirmed`, semantic, confidence: high). A living entity has a health.
A new entity starts with its max health. A saved entity keeps its health in `Health`. Each change
of the health clamps the new value to the range from 0 to the max health. When the max health
becomes less than the health, the health changes to the max health.

**DMG-ATT-002** (`black_box_confirmed`, semantic, confidence: high). Damage reads these attributes:

| Attribute | Use |
|-----------|-----|
| `max_health` | the upper limit of the health |
| `armor` | the armor reduction (DMG-RED-001) |
| `armor_toughness` | the armor reduction (DMG-RED-001) |
| `max_absorption` | the upper limit of the absorption (DMG-RED-004) |
| `safe_fall_distance` | the fall damage (DMG-FALL-002) |
| `fall_damage_multiplier` | the fall damage (DMG-FALL-002) |

The base value of each attribute is data of the entity type. ATR-BASE-003 of `attributes.md` and
own that table. ATR-DEF-001 of that document gives the default when a type has no
own value. Modifiers of items and effects change the value, as ATR-VAL-001 of `attributes.md`
states. A mob with no modifier has the base value.

**DMG-ATT-003** (`black_box_confirmed`, semantic, confidence: high). Two properties make
an entity immune to some damage types (DMG-HIT-001). They are the entity type tag
`fall_damage_immune` and the fire-immune property of DMG-ATT-004.

The zombified piglin is fire-immune and is not in `fall_damage_immune`. Thus magma does not hurt
it, and a fall does.

**DMG-ATT-004** (`design`, semantic, confidence: high). Each entity has the fire-immune property.
The entity type gives its value (section 0.5). A library user can set the value of one entity, to
true or to false. Then that value replaces the value of the type. The other entities of its type do
not change. Each rule that tests "fire-immune" reads the value of the entity.

## 2. The damage source

**DMG-SRC-001** (`source_suggested_black_box_confirmed`, semantic, confidence: high). A damage
source has four parts:

1. the damage type;
2. the causing entity, or none: the entity that is responsible, for example the player that
   attacks;
3. the direct entity, or none: the entity that touches the target, for example an arrow;
4. the source position, or none: a position that the hit comes from, when no entity gives it.

A test of a damage tag on a source is the test of that tag on the damage type of the source.

**DMG-SRC-002** (`source_suggested_black_box_confirmed`, semantic, confidence: high). The sources
of this document have no causing entity, no direct entity and no source position:

| Cause | Damage type | Rule |
|-------|-------------|------|
| a fall action | `fall`, or `stalagmite` on a pointed tip | DMG-FALL-001 |
| the step action of `magma_block` | `hot_floor` | DMG-HOT-001 |
| a crowd | `cramming` | DMG-CRW-001 |

A player attack has the type `player_attack`, with the player as the causing entity and as the
direct entity. `player-attack.md` states that source. It uses the procedure of section 3 with no
change. Section 3 marks the steps that read the causing entity.

## 3. The hit procedure

**DMG-HIT-001** A hit on a living entity first does these tests, in this order. When a test is
true, the hit is rejected and the procedure stops.

1. The entity is removed.
2. All these conditions are true:
   - the entity is invulnerable;
   - the damage type does not have the tag `bypasses_invulnerability`;
   - the causing entity is not a player in creative mode.

   Hook: the saved flag `Invulnerable` and the saved counter `invulnerable_time` make an entity
   invulnerable. Thus a player in creative mode can hit an entity with the flag `Invulnerable`.
3. The damage type has the tag `is_fire` and the entity is fire-immune (DMG-ATT-004).
4. The damage type has the tag `is_fall` and the entity type is in `fall_damage_immune`.
5. For a player, a test of DMG-PLR-001 is true. Two of these tests read the causing entity: the
   game rule `pvp` and the friendly fire of a team (`player-attack.md`, ATK-TGT-004).
6. The entity is in the dying state (section 8). This includes an entity with the health 0 that
   no hit killed (DMG-DTH-006).
7. The damage type has the tag `is_fire` and the entity has the effect `fire_resistance`. Each
   amplifier and each remaining duration count.

Provenance: `source_suggested_black_box_confirmed`; step 5 as DMG-PLR-001. Kind: semantic.
Confidence: high; step 5 as DMG-PLR-001. Experiment for step 2: ATK-E4 of `player-attack.md`;
`tools/mcrs_minecraft_probe/traces/player_attack.json`.

**DMG-HIT-002** (`source_suggested_black_box_confirmed`, semantic, confidence: high). After the
tests of DMG-HIT-001, the hit does these steps before the cooldown:

1. Hook: set the idle time of the entity to 0 (AIT-RFX-006). This step occurs before the
   cooldown, so also a hit that the cooldown rejects sets it.
2. If the amount is less than 0, set it to 0.
3. If the amount is NaN or infinite, set it to the largest finite f32 value.

The block step of DMG-SHD-001 follows step 2. Then the amount changes for freeze damage and for
helmets. Section 12 lists these steps. Step 3 follows them.

**DMG-HIT-003** (`black_box_confirmed`, semantic, confidence: high). The cooldown selects one of
three outcomes. Let `a` be the amount, `L` the last amount and `c` the damage cooldown.

1. If `c > 10` and the damage type does not have the tag `bypasses_cooldown`:
   - if `a ≤ L`, the hit is rejected;
   - else the hit is a partial hit. Apply `a - L` (DMG-HIT-004), then set `L = a`.
2. Else the hit is a full hit. Set `L = a`, set `c = 20`, apply `a` (DMG-HIT-004), and set the hurt
   time to 10.

The reductions of section 4 apply to `a - L` in a partial hit, not to `a`. A partial hit does not
change the cooldown and does not change the hurt time.

**DMG-HIT-004** (`black_box_confirmed`, semantic, confidence: high). To apply a damage `x`:

1. Compute the applied damage `y` from `x` with the reductions of section 4.
2. Let `h = max(y - A, 0)`, with `A` the absorption. Set the absorption to `A - (y - h)`.
3. If `h ≠ 0`, set the health to `health - h`, with the clamp of DMG-ATT-001.

All values are f32. The health of the entity data is the result of these f32 operations, so a
client sees the same bits as the server (DMG-NET-002).

**DMG-HIT-005** (`black_box_confirmed`, semantic, confidence: high). After the cooldown, a hit that
is not rejected does these steps:

1. Hook: record the causing entity for the kill credit and for the anger of mobs. A source with
   no causing entity records nothing. `player-attack.md` and `mob-goals.md`
   state these records. The damage record that the panic reads is GOAL-PNC-001.
2. For a full hit:
   - send the damage event (DMG-NET-001), unless the entity is blocked (DMG-SHD-002);
   - if the damage type does not have the tag `no_impact`, mark the velocity of the entity for
     the next update (DMG-NET-004, DMG-SHD-002);
   - if the damage type does not have the tag `no_knockback`, apply the knockback of DMG-KB-001,
     unless the hit is fully blocked (DMG-SHD-002).
     The three types of this document have `no_knockback`.
3. If the health is 0, start the death (DMG-DTH-001). For a full hit, play the death sound
   (DMG-NET-007).
4. Else, for a full hit, play the hurt sound (DMG-NET-007), unless the damage type has the tag
   `no_hurt_sound`.
5. Hook: record the source as the last damage source of the entity.

A partial hit sends no damage event and plays no sound. Its health change reaches the client only
through the entity data.

**DMG-HIT-006** (`black_box_confirmed`, semantic, confidence: high). In each tick, the base entity
tick of a living entity decreases the hurt time by 1 when it is more than 0. Then it decreases the
damage cooldown by 1 when it is more than 0. A player does the second decrease in another part
of its tick instead (DMG-PLR-002). Thus, on an entity that is not a player, a full hit in tick `T`
lets the next full hit occur in tick `T + 10` at the earliest. The save keeps the hurt time. It does not keep the damage cooldown or the
last amount, so a loaded entity has a damage cooldown of 0.

**DMG-KB-001** (`source_suggested_black_box_confirmed`, semantic, confidence: medium). The default
knockback applies in DMG-HIT-005 step 2. Let `x` and `z` be the horizontal components of the
direction, and let `power` be `0.4F`, widened to f64. This value is `0.4000000059604645`.

1. If the direct entity is a projectile, the direction is the horizontal velocity of the projectile
   with both components negated. The entity moves along the velocity of the projectile.
2. Else, if the damage source has a source position, the direction is the horizontal vector from
   the entity to the source position. The entity moves away from the source position. The source position of a
   damage source with no stored position is the position of its direct entity.
3. Else the direction is zero.

The procedure continues in this way:

1. Multiply `power` by `1 - k`, where `k` is the value of the attribute `knockback_resistance`.
   If `power` is 0 or less, stop.
2. While `x * x + z * z < 1.0E-5`, set `x` and `z` to `(u1 - u2) * 0.01`, with new uniform values
   `u1` and `u2` in [0, 1) for each of them.
3. Let `n` be the vector `(x, z)` with length 1, and `v` the velocity of the entity. Set the new
   velocity to `(v.x / 2 - n.x * power, vy, v.z / 2 - n.z * power)`. The new `vy` is
   `min(0.4, v.y / 2 + power)` when the on-ground flag of the entity is true. Else it is `v.y`,
   with no change. The limit 0.4 is the f64 value 0.4, not `0.4F`.
4. Mark the velocity of the entity for the next update (DMG-NET-004).

Step 3 reads the on-ground flag that the entity has at the hit. `entity-physics.md`, PHY-ORD-017,
states its value after a summon. These examples have `power = 0.4000000059604645` and the
direction `(0, -1)`:

| Velocity before the hit | On-ground flag | Velocity after the hit |
|-------------------------|----------------|------------------------|
| `(0, 0, 0)` | true | `(0, 0.4, 0.4000000059604645)` |
| `(0, -0.0784000015258789, 0)` | true | `(0, 0.36080000519752503, 0.4000000059604645)` |
| `(0, 0, 0)` | false | `(0, 0, 0.4000000059604645)` |

The extra knockback of a melee attack and of enchantments has its own rules. The knockback of an
explosion is in `explosions.md`, EXP-KNB-001. The damage types of explosions have the tag
`no_knockback`. The experiments ATK-E1, ATK-E3 and ATK-E9 of `player-attack.md` confirm step 3 for
both values of the on-ground flag. No experiment confirms the direction of a projectile or the
random direction of step 2.

### 3.1 The shield step

An entity that uses an item with the component `blocks_attacks` can block a hit. This section
states the result of the block and the steps that depend on it. REG-FLD-545 (`registry-fields.md`)
gives the shape of the component.

**DMG-SHD-001** (`source_suggested`, semantic, confidence: medium). The block step runs in the hit
procedure after DMG-HIT-002 step 2 and before the freeze and helmet steps of section 12. It has the
amount `a`. It gives a block result. The result is `none`, or an amount `b` with `0 ≤ b ≤ a`. The
result is `none` in each of these cases:

1. The entity does not block. An entity blocks when it uses an item that has `blocks_attacks`, and
   the use time of the item is at least `round(block_delay_seconds × 20)` ticks.
2. The damage type is in the set `bypassed_by` of the component.
3. The direct entity is an arrow with a pierce level above 0.

Else the step computes the angle `α` in radians. When the damage source has a source position, `α`
is the angle between two horizontal unit vectors. The first vector is the view direction of the
head yaw of the entity. The second vector points from the entity to the source position. When
the second vector has the length 0, `α` is π/2. When the damage source has no source position,
`α` is π. Then:

- If `a ≤ 0`, the result is the amount 0 when two conditions are true. The weapon item of the
  damage source has the item tag `knocks_back_players_even_with_zero_damage`. The reductions below
  give a result for the probe amount 1.0 at the angle `α`. Else the result is `none`.
- Else the reductions give the result for `a`.

Each entry of `damage_reductions` gives an amount `r`. The entry gives 0 when `α` is more than
`horizontal_blocking_angle` degrees, in f32 radians. The entry gives 0 when it has a `type` set
that does not contain the damage type. Else `r = clamp(base + factor × a, 0, a)`. The sum of the
amounts is `s`. The result is `none` when `s ≤ 0`. Else it is `min(s, a)`.

Observer: the health after a hit on a blocking entity, and the packets of DMG-SHD-002.

**DMG-SHD-002** (`source_suggested`, semantic, confidence: medium). Let the entity be blocked when
the result `b` of DMG-SHD-001 is not `none`. The amount `a - b` goes through the freeze and helmet
steps of section 12. Let `d` be the amount after these steps. DMG-HIT-003 and DMG-HIT-004 use `d`.
For a full hit, these steps differ:

1. A blocked entity gets no `damage_event` (DMG-NET-001). It plays the `block_sound` of the item
   when the item has one. The sound has the volume 1.0 and the pitch `0.8 + u × 0.4`, with a uniform
   `u` in [0, 1).
2. The velocity mark of DMG-NET-004 is set when the damage type has no tag `no_impact`, and the
   entity is not blocked or `d > 0`.
3. The default knockback of DMG-KB-001 is skipped when the entity is blocked and `d ≤ 0`. This is a
   fully blocked hit. For a blocked entity that gets the knockback, the player gets no
   `hurt_animation` (DMG-NET-006).

The result of the hit for the caller is "accepted" when the entity is not blocked or `d > 0`. Only
an accepted hit records the last damage source (DMG-HIT-005 step 5). It also runs the hit hook of
each active effect of the entity. A fully blocked hit returns "not accepted", for example to the
attack of a player. The hurt sound and the death steps do not depend on this result.

Observer: the packets, the velocity and the health after a hit on a blocking player.

**DMG-SHD-003** (`source_suggested`, semantic, confidence: medium). When `a > 0` and the entity
blocks (the cases 1 to 3 of DMG-SHD-001 do not apply), two effects follow. The block step runs
before the cooldown, so a hit that the cooldown rejects also has them. A hit with `a ≤ 0` has
neither.

1. Wear. When the entity is a player, the server adds 1 to the statistic "used" of the item. Let
   `b'` be `b`, or 0 for `none`. The wear is `0` when `b' < threshold`. Else it is
   `floor(base + factor × b')`, with the fields of `item_damage`. The item takes the wear as
   damage when the wear is above 0.
2. Reaction. This step runs when `b` is not `none`, the damage type has no tag `is_projectile`, and
   the direct entity is a living entity. It does not run for a fully blocked amount (`b ≥ a`). The
   blocking entity gets the knockback procedure of DMG-KB-001 with the power 0.5. The horizontal
   direction is the vector from the direct entity to the blocking entity.

Observer: the damage of the item in the hand of a player after a hit, and the velocity of the
blocking entity. Some entity types change step 2 (U5).

**DMG-SHD-004** (`source_suggested`, semantic, confidence: medium). The hit has two amounts that
the advancement triggers `entity_hurt_player` and `player_hurt_entity` read (`predicates.md`,
PRED-DMG-004, PRED-DMG-005):

- `dealt` is the amount `a` after DMG-HIT-002 step 2. The block step has not changed it.
- `taken` is the amount `d` of DMG-SHD-002: after the block step, the freeze factor 5 and the helmet
  factor 0.75. The armor, the effect `resistance` and the absorption do not change it.
- The trigger also has the flag "blocked" of DMG-SHD-002.

A trigger runs only for a hit that the cooldown accepts (DMG-HIT-003). When the target is a
server player and `b` is not `none`, the server adds `round(b × 10)` to the statistic "damage
blocked by shield" of that player. The server does not add it when `b` is 3.4e37 or more.

**DMG-SHD-005** (`source_suggested`, wire, confidence: medium). The server handles these actions of
the packet `player_action` that touch the use of an item. BRK-REQ-001 (`block-breaking.md`) gives
the layout and the other actions.

| Action | Name | Effect on the use of an item |
|--------|------|------------------------------|
| 6 | `release_use_item` | The server runs the release of the item, for example the shot of a bow. Then the use stops. |
| 7 | `cancel_use_item` | The use stops. The release of the item does not run. |
| 8 | `swap_item_with_offhand` | The server swaps the two hand stacks, and the use stops. A spectator does nothing. |

The server ignores each action until the client has loaded the level. Each action sets the idle
time of the player to 0. The client sends the action 7 with the position `(0, 0, 0)`, the face 0 and
the sequence 0. A player that gets the action 7 does not block at the next hit.

## 4. Reductions

**DMG-RED-001** (`black_box_confirmed`, semantic, confidence: high). If the damage type does not
have the tag `bypasses_armor`, armor reduces the damage `x`. Let `v` be the armor value as f32 and
`t` the armor toughness. All operations are f32:

1. `k = 2 + t / 4`.
2. `r = clamp(v - x / k, v × 0.2, 20)`.
3. `x = x × (1 - r / 25)`.

The types `fall` and `cramming` have `bypasses_armor`. The type `hot_floor` does not. Thus a
zombie with armor 2 loses `0.94` health on magma: `r = clamp(2 - 0.5, 0.4, 20) = 1.5`.

**DMG-RED-002** (`black_box_confirmed`, semantic, confidence: high). The effect `resistance` with
the amplifier `p` reduces the damage `x` when all these conditions are true:

- the entity has the effect;
- the damage type does not have the tag `bypasses_effects`;
- the damage type does not have the tag `bypasses_resistance`.

The reduction is:

1. `n = 25 - (p + 1) × 5`, an integer.
2. `x = max((x × f32(n)) / 25, 0)`, in f32, in this order. `x × (n / 25)` gives other bits.

Thus the amplifier 4 and more gives 0.

**DMG-RED-003** (`source_suggested`, semantic, confidence: medium). The order of the reductions is
armor (DMG-RED-001), then `resistance` (DMG-RED-002), then the protection of enchantments. The
enchantments are items, so section 12 lists them. An entity without items has no protection.

**DMG-RED-004** (`black_box_confirmed`, semantic, confidence: high). Absorption applies after the
reductions (DMG-HIT-004 step 2). It applies to mobs and to players. The value stays in the range
from 0 to the value of `max_absorption`. The effect `absorption` raises `max_absorption` and sets
the absorption. `status-effects.md` states the effect (EFX-ACT-005, EFX-ACT-006).

## 5. Fall damage

**DMG-FALL-001** (`source_suggested_black_box_confirmed`, semantic, confidence: high). The fall
action of PHY-FALL-001 step 4 gives the fall distance `d` (f64) to the block at the effect
position. The block gives a fall distance `d'`, a fall multiplier `m` and a damage type, from the
table of DMG-FALL-004. Then the entity takes the fall damage of DMG-FALL-002 with these values.

**DMG-FALL-002** (`black_box_confirmed`, semantic, confidence: high). The fall damage of a living
entity, for `d'`, `m` and a damage type:

1. If the entity type is in `fall_damage_immune`, stop. Thus an immune type also gets no fall
   sound.
2. `n = floor((((d' + 1.0E-6) - s) × m) × f)`, in f64, in this order. Here `s` is the value of
   `safe_fall_distance`, `f` is the value of `fall_damage_multiplier`, and `m` is widened. `n` is a
   32-bit signed integer: a value above its range becomes the largest value, and NaN becomes 0.
3. If `n > 0`, play the fall sounds of DMG-FALL-005, then do a hit with the amount `n` as f32.

The game rule `fall_damage` applies only to a player (DMG-PLR-001). A mob takes fall damage when
the game rule is false (experiment D2).

D1 gives the values for a zombified piglin. A fall of 78 blocks onto
`honey_block` gives 15 damage, so the piglin keeps 5 health.

**DMG-FALL-003** Hook. The fall action applies also to each passenger (PHY-RCH-002), with the
same `d'`, `m` and damage type. That hit changes another entity. Thus it is a write of PHY-CMP-015,
and the vehicle is the writer. It is not an own hit of DMG-ORD-002.

Provenance: `source_suggested`. Kind: semantic. Confidence: medium.

**DMG-FALL-004** (`source_suggested_black_box_confirmed`, semantic, confidence: high). The fall
action of each block. D1 and D12 confirm each row. The farm needs only the default row and
`honey_block`.

| Block | `d'` | `m` | Damage type | Other effect |
|-------|------|-----|-------------|--------------|
| each block not in this table | `d` | `1.0F` | `fall` | none |
| `honey_block` | `d` | `0.2F` | `fall` | entity event 54 and the sound `block.honey_block.slide` at each fall action, also with no damage (DMG-NET-003). When the damage is more than 0, also the fall sound of the block |
| `hay_block` | `d` | `0.2F` | `fall` | none |
| `slime_block` | `d` | `0.0F` | `fall` | none. The block gives no fall damage, also with the shift key state on |
| the block tag `beds`, `shelf_mushroom` | `d × (1 - 0.5F)` | `1.0F` | `fall` | none |
| `powder_snow` | — | — | — | no damage. A fall sound when `d ≥ 4` |
| `pointed_dripstone`, `icicle`, with the properties `vertical_direction=up` and `thickness=tip` | `d + 2.5` | `2.0F` | `stalagmite` | none |
| `pointed_dripstone`, `icicle`, other states | `d` | `1.0F` | `fall` | none |
| `farmland` | `d` | `1.0F` | `fall` | the block domain can trample the farmland |
| `turtle_egg` | `d` | `1.0F` | `fall` | the block domain can break an egg |

The bounce action of a bed and of a slime block is part of `entity-physics.md` (PHY-RST-001). The
block effects of farmland and of the egg are writes of the block domain (DMG-ORD-002). The block
flag `STEP_ACTION` does not tell `magma_block` from the other step blocks.

**DMG-FALL-005** (`source_suggested_black_box_confirmed`, semantic, confidence: medium). When the
fall damage `n` is more than 0, the server plays two sounds at the entity before the hit:

1. the fall sound of the entity: the big sound when `n > 4`, else the small sound. A monster uses
   `entity.hostile.big_fall` and `entity.hostile.small_fall`. Other types use
   `entity.generic.big_fall` and `entity.generic.small_fall`, unless the type has its own sounds;
2. the fall sound of the block under the entity, at `y - 0.2`. The volume is the volume of the
   sound group of that block × 0.5. The pitch is the pitch of the group × 0.75.

Let the fall power `p` be `max(0, floor((d + 1.0E-6) - s))`, in f64 with `d` before the block
changes it. When `p > 0`, the server sends block particles of the block at the effect position
(DMG-NET-007). Air gives no particles.

## 6. The damage of a magma block

**DMG-HOT-001** (`black_box_confirmed`, semantic, confidence: high). The step action of
`magma_block` (PHY-RCH-002) does a hit of the type `hot_floor` with the amount `1.0` on a living
entity. It does nothing when the shift key state of the entity is on. A mob never has it.

The step action occurs in each tick in which the entity is on the ground on the block (PHY-ORD-001
step 14). Thus the cooldown sets the rate. A pig loses 1 health each 10 ticks, and dies in its
tenth hit. A zombie loses `0.94` each 10 ticks because of its armor (DMG-RED-001). A zombified
piglin, a magma cube and a strider take no damage, because they are fire-immune.

Other blocks with a step action do not do damage. Each other damage of a block is an inside
action (PHY-RCH-007) and is out of scope.

## 7. Crowd damage

**DMG-CRW-001** (`black_box_confirmed`, semantic, confidence: high). The crowd damage of PHY-PSH-007
is a hit with the source of DMG-SRC-002. The value `n` of PHY-PSH-007 comes from a resource of the
dimension world, as the game rule `random_tick_speed` does. The host holds the value of
`max_entity_cramming` (default 24). Each dimension world copies it. A read
from the save and a `gamerule` command are hooks.

**DMG-CRW-002** A candidate of PHY-PSH-002 must be alive (PHY-ORD-012). A death thus removes the
entity from the count of each later entity of its crowd in the same tick. This rule states that
effect without the order of the reference:

1. The count reads each entity in its state at the start of the tick (PHY-CMP-012). The box of
   the counting entity and the box of each candidate are the boxes of that state. The count never
   reads a position from later in the tick. It also does not read the position after the own move.
2. An entity that is in the dying state at the start of the tick is a candidate of no entity. Its
   order key has no effect. Such a death comes from an earlier tick, from a hit of a client packet
   (ATK-ORD-002) or from a hit of a command (DMG-ORD-004).
3. In one tick, the entities of one crowd do their crowd step in the order of their order keys
   (PHY-CMP-013). The lowest key is first.
4. The count of PHY-PSH-007 steps 2 and 4 leaves out each candidate with a lower order key that
   died in the pass or in the apply step of this tick. The death can come from a hit of its base
   entity tick, its step action, its fall action, its crowd hit or a hit from another entity.
5. A candidate with a higher order key stays in the count, also when it dies later in the tick.

Only the count leaves out the deaths of step 4. The pushes use the values at the start of
the tick (PHY-CMP-012). Thus such a death reaches the flag `pushable` of the push in the next tick.

The pass applies the rule through the sorted queue (DMG-ORD-002):

1. The tick of each entity keeps the counts of PHY-PSH-007 steps 2 and 4, its candidate list and
   its draw of step 3. The candidate list holds each entity that the step 2 count counts, with
   its order key and its passenger state. The tick does not apply a crowd hit.
2. When the step 2 count is more than `n - 1` and the draw is 0, the entity adds a crowd hit to
   the sorted queue. The crowd hit holds both counts and the candidate list.
3. The apply step takes the crowd hit at its place in the sorted queue. It finds each entity of
   the candidate list that died in the pass or in the apply step of this tick and has a lower
   order key. The apply step subtracts each such entity from the step 2 count. It subtracts it from the
   step 4 count only when that count contains it, thus only when the entity was not a passenger.
   The apply step does no second query of the entities, and it reads no position and no box.
   The target of the crowd hit can be at another position in the apply step. That position does
   not change the counts.
4. When the step 4 count is still more than `n - 1`, the apply step applies the crowd hit. A death
   from that hit joins the deaths that step 3 subtracts for the later entities.

A tick in which no entity draws 0 in a crowd adds no crowd hit.

Thus a crowd of `n + 1` loses at most one entity to crowd damage in one tick. When a death leaves
`n` entities, the crowd damage stops for the others. The experiments D6 and D7 show this:

| Crowd in a cell of 1 × 1 blocks | Health of each | Crowd deaths | Tick of the deaths |
|---------------------------------|----------------|--------------|--------------------|
| 25 | 20 | exactly 1 in each of 16 trials | tick 31 to 35 |
| 30 | 20 | exactly 6 in each of 8 trials | tick 32 to 38; up to 4 in one tick |
| 25 | 5 | exactly 1 in each of 10 trials | tick 1 |
| 30 | 5 | exactly 6 in each of 6 trials | tick 1 |

Without this rule, each of the 25 entities with 5 health dies with the chance 1 in 4 in the first
tick. The crowd then loses about 6 entities, not 1. Section 13 records the difference in the order
as DMG-DEV-001. Experiment D15 shows step 2: a crowd of 25 with one entity that a command
killed before the first step takes no crowd hit while the dead entity stays in the world.

Provenance: `black_box_confirmed` (D6, D7, D15). Kind: deviation (DMG-DEV-001). Confidence: high.

**DMG-CRW-003** (`black_box_confirmed`, semantic, confidence: high). The rate of crowd hits follows
from PHY-PSH-007 step 3 and from the cooldown. While the count stays more than `n - 1`:

- the first hit comes after `G + 1` ticks;
- each later hit comes `10 + G` ticks after the previous hit;
- `G` is a geometric variable with the chance `1/4`: `P(G = k) = (3/4)^k × 1/4`.

The mean gap between two hits is 13 ticks. An entity with the health `h` dies at its hit number
`ceil(h / 6)`. A zombified piglin with 20 health dies at its fourth hit, at about tick 43 on
average. The first death of a crowd of 25 comes earlier, because it is the first of 25 entities.

Each crowd hit, also a rejected one, sets the idle time to 0 (DMG-HIT-002 step 1). Thus an entity that
draws crowd damage often does not reach the idle time of the despawn rule (AIT-VAN-020).

## 8. Death

**DMG-DTH-001** (`black_box_confirmed`, semantic, confidence: high). When a hit leaves the health
at 0, the entity dies. The death occurs one time for each entity. It does these steps:

1. Give the kill credit to the causing entity of the last records (DMG-HIT-005 step 1), if there is
   one. `player-attack.md` states the credit.
2. Change to the dying state. From now on, the entity is not alive.
3. Send the death event (DMG-DTH-002).
4. Drop the loot and the experience. `experience.md` states the experience (XP-DRP-001). The
   drop uses the source of the death and the time since the last hit by a player.
   - A mob drops the loot table `minecraft:entities/<type>` of its entity type, when the game rule
     `mob_drops` is true. `mob-animals.md`, ANIM-DROP-001, states the animals.
   - The table gets the dying entity, the death position, the damage source, the attacking entity,
     the direct attacking entity and the last damage player. DMG-DEV-005 states the inputs that are
     absent.
   - The key of the loot stream contains the UUID of the mob. It is the value that LOOT-RND-009
     asks for to tell the source apart.
   - A mob with a loot table seed other than 0 uses no key. It uses the generator of LOOT-RND-004
     for a seeded table.
   - The roll reads the on-ground flag, the items that a player holds or wears, the blocks, the
     weather and the clocks.
   - A plugin point fires one time for each death of a mob when `mob_drops` is true. It also fires
     when the table is absent, is empty, gives no stack or does not roll. The list of stacks is
     then empty.
   - At this point, a plugin can change the stacks before the item entities appear. To refuse a
     stack, it destroys the stack. To change a stack, it changes the components of the stack. To add
     a stack, it makes the stack and launches it.
   - After the plugins, the server launches only the stacks of the death that have no place. A stack
     that a plugin put into a container stays there.
5. Send the entity event 3 to the tracking players (DMG-NET-003).
6. Set the pose to `dying` (DMG-NET-002).

**DMG-DTH-002** (`source_suggested`, semantic, confidence: medium). The death event is a fact that
a user of the library can read. It identifies the entity and its type. It has the damage source of
the death, the kill credit and the last player hit (`player-attack.md`). The game event
`entity_die` occurs at the death position. Game events are out of scope.

The death position is the position of the entity when the hit that kills it applies. Each effect
of the death that has a position uses this position: the loot, the experience
(XP-DRP-001) and the game event. The death event holds this position, so a user of the library
that reads the event gets it. A move of the entity after the hit does not change it. Example: an entity dies from
a hit of its base entity tick and then does its travel step in the same tick (DMG-DTH-004). Its
loot appears at the position before that travel step.

**DMG-DTH-003** The death time counts the base entity ticks that the entity does in the dying
state. Each such base entity tick increases the death time by 1, after the decreases of
DMG-HIT-006. In the base entity tick in which the death time reaches 20, the server sends the
entity event 60 to the tracking players and removes the entity. Thus the server removes the
entity in its 20th base entity tick in the dying state. A tick in which the entity does no base
entity tick, for example a frozen tick, does not count. A player does its base entity tick also
in a frozen tick (`command-tick.md`, CMD-TICK-012).

Let `D` be the tick in which the hit that kills the entity applies. Let the entity do a base
entity tick in each tick from `D` on. The place of the hit in tick `D` then sets the tick of the
removal:

| Place of the hit in tick `D` | First base entity tick in the dying state | Removal | Death time at the end of tick `D` |
|------------------------------|-------------------------------------------|---------|-----------------------------------|
| before the base entity tick of the target: a hit of a client packet (ATK-ORD-002), a hit of a command (DMG-ORD-004) | `D` | `D + 19` | 1 |
| in the base entity tick of the target, before its death time step (ENV-ORD-001 step 1) | `D` | `D + 19` | 1 |
| in the apply step after the pass (DMG-ORD-001, DMG-ORD-002): an own hit of step 8 or later, a crowd hit, a hit from another entity | `D + 1` | `D + 20` | 0 |

In the reference, a hit from an entity that ticks before the target in tick `D` gives the removal
in `D + 19`. In mcrs, that hit applies in the apply step and gives `D + 20` (PHY-DEV-005).

A player does its base entity tick in its server part (PHY-ORD-010 step 6). The server part of
each player comes after the apply step of the pass. In the reference, it comes after the tick of
each entity of the dimension. Thus each hit of tick `D` that kills a player gives the removal in
`D + 19`. A hit of the entity pass on a player is also
such a hit. `player-death.md`, PLD-DTH-002, states the rest of the removal of a player.

The removal occurs in the same tick, on the same path as the removal of an item that reached its
lifetime. The removal is not a request of the life cycle and not a claim. The tracker sends
`remove_entities` in the same tick (TRK-LIFE-004).

An entity whose hurt time or damage cooldown is more than 0, or that is in the dying state, does
not rest. Thus these counters run in each tick (PHY-SKIP-004). A death changes no body. An entity
that is in the dying state at the start of the tick is not pushable in the pushes of that tick.
After a death in the apply step, the pushes of the next tick read the flag `pushable` of the dead
entity as false (PHY-CMP-012).

Provenance: `black_box_confirmed` (D4, D14); `source_suggested` for a player. Kind: semantic;
deviation (PHY-DEV-005). Confidence: high; medium for a player.

**DMG-DTH-004** An entity in the dying state:

- rejects each hit (DMG-HIT-001 step 6);
- is not pushable (PHY-ORD-012), so it is not a candidate of a push or of a crowd count;
- is not selected by an entity selector of a command, for example `@e`;
- has an AI step with no AI decision: the input is 0 on each axis, and the jump input is false
  (`entity-physics.md`, PHY-ORD-019);
- still does its travel step and its block effects step, so it can fall and move. A dying entity
  that is not a player always falls: it does a travel step with gravity, also with
  `NoAI` or `NoGravity` true (`entity-physics.md`, PHY-ORD-019, PHY-DEV-016). A dead player
  does no block effects step (`player-death.md`, PLD-DTH-006);
- still pushes the other entities in its push step (PHY-PSH-001). A dead player pushes no entity
  (`player-death.md`, PLD-DTH-006);
- keeps its box, because the pose `dying` has the dimensions of the pose `standing` for a mob;
- stays in the world and counts in each count that does not test the alive state, for example the
  mob cap of `natural-spawning.md`;
- keeps the death time in the save.

Provenance: `source_suggested_black_box_confirmed`. Kind: semantic. Confidence: medium.

**DMG-DTH-005** (`design`, semantic, confidence: medium). The state that the physics step reads
is the only authority for the health and the dying state. This state holds the health, the
absorption, the last amount, the damage cooldown, the hurt time, the death time, and the fact that
the entity died (DMG-DTH-001). No second copy
of the health or of the pose exists. The tracker reads the entity data entries 6 (pose) and 9
(health) from this state. The pose `dying` follows from the death of DMG-DTH-001, not from the
health 0 alone (DMG-DTH-006). The grid tests the alive
state for the flag `pushable`.

**DMG-DTH-006** (`source_suggested_black_box_confirmed`, semantic, confidence: high). A living
entity with the health 0 is in the dying state, also when no hit killed it. An example is an
entity that a command summons with `Health:0f`. Such an entity:

- rejects each hit, also before its first tick (DMG-HIT-001 step 6). The rejected hit changes no
  health, no idle time, no damage cooldown, no hurt time and no record. It sends no packet and
  plays no sound;
- does none of the steps of DMG-DTH-001. It gives no kill credit, sends no death event, drops no
  loot and no experience, and sends no entity event 3. Its pose does not change to `dying`;
- counts its death time and is removed as DMG-DTH-003 states.

Observer: the reply of `/damage`, the health, the hurt time, the packets of the entity and the
item entities after the removal. Experiment D18.

## 9. Packets that a client sees

**DMG-NET-001** (`black_box_confirmed`, wire, confidence: high). A full hit sends the packet
`damage_event` (play clientbound 26) to the tracking players, and to the entity when it is a player.
The fields are:

| Field | Type | Value |
|-------|------|-------|
| entity | VarInt | the network id of the entity |
| damage type | VarInt | the network id of the damage type (REG-NET-006) |
| causing entity | VarInt | the network id of the causing entity plus 1, or 0 for none |
| direct entity | VarInt | the network id of the direct entity plus 1, or 0 for none |
| source position | Boolean, then 3 × f64 when true | the source position, when the source has one |

With the vanilla data pack, the network ids are 2 for `cactus`, 4 for `cramming`, 10 for `fall`
and 20 for `hot_floor`. A partial hit, a rejected hit and a hit that a blocking entity blocks send no
`damage_event`. The client uses
the packet to play the hurt animation and the hurt sound of the type.

**DMG-NET-002** (`black_box_confirmed`, wire, confidence: high). The health is the entity data
value with the index 9 and the serializer 3 (f32). The pose is the value with the index 6 and the
serializer 20; the pose `dying` is 7. When the health or the pose changes, the next update of the
entity sends the changed values in `set_entity_data` (play clientbound 102). The death sends the
pose and the health in one packet, for example `06 14 07 09 03 00 00 00 00 ff` after the entity id.

**DMG-NET-003** (`black_box_confirmed`, wire, confidence: high). The packet `entity_event` (play
clientbound 35) has the entity id as a 32-bit integer and the event as a byte. Damage uses these
events:

| Event | When | Client effect |
|-------|------|---------------|
| 3 | the death (DMG-DTH-001 step 5) | the death sound; a mob starts the death animation |
| 60 | the removal in the 20th base entity tick in the dying state (DMG-DTH-003) | the smoke particles of the death |
| 54 | each fall action on `honey_block` (DMG-FALL-004) | the particles of the honey |

The server sends `remove_entities` (play clientbound 79) in the update of the tick of the
removal, after the entity event 60.

The events `damage_event` and `entity_event` go to the tracker as a subject event of the muxer,
a signal of the entity event, with the body of the packet. For one subject in one tick, each viewer gets
the packets in this order:

1. the signals and the sounds, in the order of their causes in the tick. For a hit that kills:
   `damage_event`, the death sound, the spawn of the drops, then the entity event 3. For a fall:
   the fall sounds, `damage_event`, then the hurt sound. A fall onto honey adds the slide sound and
   the entity event 54 first, and the block fall sound of its row last (D13);
2. the update packets of TRK-UPD-002;
3. the velocity of DMG-NET-004;
4. at the removal, `remove_entities` (TRK-REM-001).

D9, D13 and TRK-E1 show this order. The sounds do not go through the tracker; they go to the
players near the position (DMG-NET-007). Thus only their place among the packets of one tick is
stated, not a channel.

**DMG-NET-004** (`black_box_confirmed`, semantic, confidence: high). A full hit of a damage type
without the tag `no_impact` marks the velocity. At the end of the next tracker tick, after the
update packets, the tracker sends `set_entity_motion` (play clientbound 104). The viewers and the
entity itself get it. Then the tracker clears the mark (TRK-UPD-007). The mark does not make the tracker tick an
update. D9 shows the packet after `set_entity_data`. The packet carries the velocity that the
entity has at the tracker tick. For a hit before the pass, this is the velocity after the tick of
the entity (`player-attack.md`, ATK-KB-005).

**DMG-NET-005** (`black_box_confirmed`, wire, confidence: high). The server part of a player sends
`set_health` (play clientbound 107) to that player when one of these values changed since the last
`set_health`:

- the health;
- the food level;
- the state "the saturation is 0".

The fields are the health (f32), the food level (VarInt) and the saturation (f32). The server also
sends the health of the player in its entity data (DMG-NET-002).

**DMG-NET-006** Let the target be a player. A full hit of a damage type without the tag
`no_knockback` that the target does not block sends the packet `hurt_animation` (play clientbound 44) to that player only
(DMG-HIT-005 step 2). The packet also goes when the attribute `knockback_resistance` stops the
knockback (DMG-KB-001 step 1). A hit of a type with the tag `no_knockback` sends no
`hurt_animation`. `player-attack.md`, ATK-NET-004, states the fields.

Provenance: `source_suggested_black_box_confirmed`. Kind: wire. Confidence: high.

**DMG-NET-007** (`source_suggested_black_box_confirmed`, semantic, confidence: medium). The server
sends these sounds as `sound` packets (play clientbound 120) at the position of the entity:

- the hurt sound, at each full hit that does not kill (DMG-HIT-005 step 4);
- the death sound, at a death by a full hit (DMG-HIT-005 step 3);
- the fall sounds of DMG-FALL-005;
- the sound `block.honey_block.slide` of DMG-FALL-004.

A partial hit and a rejected hit send no sound. D9 recorded one `sound` packet after each
`damage_event` of a hit of magma. The vanilla client also plays a hurt sound from `damage_event`;
that is a separate sound of the client. A `sound` packet goes to each player within 16 blocks,
or 16 × the volume when the volume is more than 1. The sound event of a hurt and of a death is data
of the entity type: for a zombified piglin, `entity.zombified_piglin.hurt` and
`entity.zombified_piglin.death`. The default is `entity.generic.hurt` and `entity.generic.death`.
The pitch and the seed are random, so a test compares only the sound event, the source and the
position. D13 decoded the packets. The source is 5 (`hostile`) for a zombified piglin and a
zombie. The volume is 1.0 for a hurt, a death and a fall sound of the entity. The fall sound of
a block has the volume and the pitch of DMG-FALL-005.

The fall particles go in `level_particles` (play clientbound 49) to each player within 32 blocks.
The count is an integer: `c = trunc(150.0 × min(f64(0.2F) + p / 15.0, 2.5))`, in f64, with `p`
the fall power of DMG-FALL-005.

## 10. Rules for a player only

The fall distance of a player comes from the moves of the client.

**DMG-PLR-001** A hit on a player is rejected in each of these cases:

- the causing entity is a player, and the game rule `pvp` is false;
- the causing entity is a player on the same team as the target, and that team does not allow
  friendly fire. A target with no team does not reject the hit by this test. Teams are a hook;
- the player has the invulnerable ability of creative mode or spectator mode, and the damage type
  does not have the tag `bypasses_invulnerability`;
- the damage type has the tag `is_fall` and the game rule `fall_damage` is false;
- the damage type has the tag `is_fire` and the game rule `fire_damage` is false;
- the damage type has the tag `is_drowning` and the game rule `drowning_damage` is false;
- the damage type has the tag `is_freezing` and the game rule `freeze_damage` is false.

A mob does not read these game rules. The tests of the causing entity apply to each damage type,
not only to an attack. The causing entity can be the target itself, for example the player that
primed a TNT. ATK-TGT-004 of `player-attack.md` applies these tests to an attack.

Provenance: `source_suggested_black_box_confirmed`; `source_suggested` for the test of the team.
Kind: semantic. Confidence: high; medium for the test of the team. Experiment for the test of
`pvp` and the test of creative mode: ATK-E7 of `player-attack.md`;
`tools/mcrs_minecraft_probe/traces/player_attack.json`.

**DMG-PLR-003** (`source_suggested`, semantic, confidence: high). A hit on a player scales with the
difficulty when the damage type has the scaling `always`. The damage type has the scaling `always`
in its data. The scaling `when_caused_by_living_non_player` applies when the causing entity is a
living entity that is not a player. The test of DMG-PLR-001 and the test for the invulnerable
ability come first. Then the amount changes in this way:

- on peaceful, the amount is 0;
- on easy, the amount is `min(amount / 2 + 1, amount)`;
- on normal, the amount does not change;
- on hard, the amount is `amount * 3 / 2`.

A hit with the amount 0 after this step is rejected. The three damage types of this document have
the scaling `when_caused_by_living_non_player`. Their sources have no causing entity, so they do
not scale. The damage types `explosion` and `player_explosion` have the scaling `always`.

**DMG-PLR-002** A player does its tick in two parts in each server tick:

1. In the tick list of its dimension (PHY-ORD-010 step 4), the damage cooldown of the player
   decreases by 1 when it is more than 0.
2. In the server part of the player (PHY-ORD-010 step 6), the player does its base entity tick.
   That tick decreases the hurt time and advances the death time (DMG-HIT-006, DMG-DTH-003). It
   does not decrease the damage cooldown.

Both parts run in each server tick, also when the client sends no move. Both parts also run in a
frozen tick (`command-tick.md`, CMD-TICK-012). Thus, in one server tick, the decrease of the
damage cooldown comes after the hits of the packet phase. It comes before each own hit of the
server part. Examples are the hits of the base entity tick (`environment-damage.md`, ENV-ORD-001),
the block effects and the hunger. In mcrs, the decrease also comes after each hit of another
entity on the player (`player-attack.md`, ATK-DEV-007). Such a hit thus has the place of a hit of
the packet phase in the intervals below.

Let a full hit of the packet phase occur in tick `T`. Then an own hit of the server part can be a
full hit in tick `T + 9`. Let a full own hit of the server part occur in tick `T`. Then a hit of
the packet phase can be a full hit in tick `T + 11` at the earliest. Two full hits of the same
part are 10 ticks apart at the least.

The intervals of 9 and 11 ticks are the behaviour of the game, and mcrs keeps them. They follow
from the two parts of the tick of a player, so they are not a deviation.

Experiment D17 shows both intervals. In D17, a hit of a tick function has the place of a hit of
the packet phase: it comes before both parts of the tick of the player (DMG-ORD-004). A mob in the
same experiment shows the interval 10 in both directions (DMG-HIT-006).

Provenance: `source_suggested_black_box_confirmed` (D17); `black_box_confirmed` for a frozen tick
(D16, the probe scenario `tools/mcrs_minecraft_probe/scenarios/frozen_health.json`). Kind:
semantic; deviation for a hit of another entity (`player-attack.md`, ATK-DEV-007). Confidence:
high.

## 11. The place of damage in the tick

**DMG-ORD-001** In the tick of a living entity that is not a player (PHY-ORD-002), damage occurs at
these steps:

1. Step 2, the base entity tick: the decreases of DMG-HIT-006, then the death time of DMG-DTH-003.
2. Step 8, the block effects step, in the order of PHY-ORD-001 step 14. First comes the hit of the
   step action (DMG-HOT-001), then the inside actions, then the hit of the fall action
   (DMG-FALL-001).
3. Step 9, the push step: the crowd hit, before the pushes (PHY-PSH-007).

A hit that a client packet causes, for example an attack, applies when the server
handles that packet, in the packet phase (`player-attack.md`, ATK-ORD-002). A later packet of the
same packet phase sees the hit (PHY-ORD-018). In mcrs, the hits of the client packets of a tick
apply after the last packet of the tick, so a later packet does not see them (ATK-DEV-006). In
both, the target then does its own tick with the health after the hit (ATK-ORD-005). DMG-ORD-004
states the place of a hit of a command.

In the pass, a hit from another entity applies in the apply step of the tick that wrote it
(PHY-CMP-015, AIT-RFX-006). That apply step comes after the tick of each entity of the pass, and
before the server sends the changes of the tick. Thus the target does its own tick with the health
from before such a hit. The update of the same tick sends the new health. On a player, that apply
step comes before the decrease of the damage cooldown of DMG-PLR-002 (`player-attack.md`,
ATK-DEV-007).

The order is visible. An entity that lands on magma takes the `hot_floor` hit first, as a full
hit. The fall hit of the same tick is then a partial hit, so the damage event names `hot_floor`.

Provenance: `source_suggested_black_box_confirmed`. Kind: semantic; deviation
(`player-attack.md`, ATK-DEV-006). Confidence: high.

**DMG-ORD-002** In the pass, the own hits of an entity are entries of the sorted queue, as the hits
from other entities are. The own hits are the hits
that the tick of the entity gives to itself in step 8 and later:

- the hit of the step action (DMG-HOT-001);
- the hits of the inside actions (`environment-damage.md`, ENV-FIR-010 and section 5);
- the hit of the fall action (DMG-FALL-001);
- the freezing hit (`environment-damage.md`, ENV-FRZ-003);
- the crowd hit (DMG-CRW-002).

The tick of the entity reads the block at the effect position from the block copy of the pass
(PHY-CMP-009). It adds the own hits to the sorted queue with its own writer key, in the order
of DMG-ORD-001 and ENV-ORD-001. The apply step applies them in that order (PHY-CMP-015). The hits of
step 2, the base entity tick, apply at their step in the tick, in the order of PHY-CMP-015. The
apply step after the pass does not contain them. A death there changes the AI step and the travel
step of the same tick (DMG-DTH-004).

An own hit does not stop the tick of the entity. Each effect of step 8 runs, also when an earlier
own hit of the tick kills the entity in the apply step. Thus, in the pass, an own hit never stops
the sequence of ENV-FIR-010. The tick does not preview its own hits. DMG-DEV-003 records this
difference.

The apply step applies the hits on one target in the order of the writer key (PHY-CMP-015). The
own hits have the writer key of the target. Thus a hit from a writer with a lower writer key comes
before the own hits. A hit from a writer with a higher writer key comes after them. The tick
order of the entities does not change this order. DMG-DEV-004 records the difference.

With the vanilla data pack, the result of the tick is the same as with each own hit at its step,
except for the cases of DMG-DEV-003 and DMG-DEV-004. The damage types of the own hits have the tag
`no_knockback`, so an own hit changes no velocity. A dying entity still does its push step
(DMG-DTH-004). The tick reads the other entities at their state from the start of the tick
(PHY-CMP-012). The reason for the sorted queue: a user of the library can change or cancel each hit
before the apply step. DMG-DEV-002 records the case of a data pack that removes the tag.

The packets of each hit keep the order of DMG-NET-003. The part of an action that writes a block
stays a write of the block domain (PHY-BLK-001). The cooldown makes the order of the hits visible
(DMG-ORD-001).

Provenance: `design`. Kind: deviation (DMG-DEV-002, DMG-DEV-003, DMG-DEV-004). Confidence: medium.

**DMG-ORD-003** (`black_box_confirmed`, semantic, confidence: high). Two hits on one entity in one
tick, with the amounts `a` and `b`, no reduction and no damage type of the tag `bypasses_cooldown`,
change the health by the same value in each order. Let `c` and `L` be the values of DMG-HIT-003
before the hits. When `c` is 10 or less, the value is `max(a, b)`: the first is a full hit, and the second is a partial hit with the
difference, or a rejected hit. When `c > 10`, the value is `max(a, b, L) - L`. The
order changes only the damage type of the damage event and of the death. Armor and `resistance`
are not linear, so with them the total can differ by a small amount.

A hit with a damage type of the tag `bypasses_cooldown` is always a full hit (DMG-HIT-003), so the
order then changes the health. Example: the health is 20, a hit of 2 has that tag, and a hit of 5
does not. The order "2, then 5" gives 15. The order "5, then 2" gives 13. In the corpus the tag has
only the type `generic_kill` of the command `kill`.

**DMG-ORD-004** A hit of a command, for example of `damage` or `kill`, takes effect when the command
runs (`command-damage.md`, CMD-DMG-003; `command-kill.md`, CMD-KILL-006). The hit applies before
the next command, so each later command of the same tick reads the target after the hit.
`command-damage.md`, CMD-DMG-005, states how two hits of commands on one target in one tick
compose. The source of the command sets its place in the tick:

| Source of the command | When the command runs | First entity pass that sees the hit |
|-----------------------|-----------------------|-------------------------------------|
| a client | in the packet phase, before the other packets of the clients, in the order of arrival (PHY-ORD-018) | the pass of the same tick |
| the server console, the remote console | in the packet phase, before the packets of the clients, in the order of arrival | the pass of the same tick |
| a function of the tag `#minecraft:tick` | after the packet phase, before the dimensions tick | the pass of the same tick |
| a function that `schedule` starts | in the time step of the overworld (PHY-ORD-010 step 3) | the pass of the same tick |
| a command block | in the scheduled block ticks of its dimension (PHY-ORD-010 step 3) | the pass of the same tick |

Thus a mob that a hit of a command knocks back moves in the first entity pass after the command.
The update after that pass sends the velocity after the travel step of the mob (DMG-NET-004). The
base entity tick of that pass decreases the hurt time and the damage cooldown (DMG-HIT-006).

The reference runs a command of the server console at the end of a tick, after the server part of
the players. Between that place and the packet phase of the next tick, no entity ticks and only
commands run.
An observer also does not know when a console command arrives relative to the tick. Thus the two
places give the same result to an observer. In both, the mob moves in the next entity pass after
the command runs.

A command of a client runs before the attack packets of the same packet phase (PHY-ORD-018). Thus
it does not see their hits, also when the client sent the attack first.

A user of the library can change or cancel each hit of a command before it applies. The user gets
the hit of one command before the next command runs.

Provenance: `source_suggested`; `design` for the change of a hit by a user of the library.
Kind: semantic. Confidence: medium.

## 12. Out of scope

| Subject | Where it is stated, or the reason | Hook |
|---------|-----------------------------------|------|
| the shield step | DMG-SHD-001 to DMG-SHD-005. The disable of a shield by an attack is out of scope. | DMG-HIT-002 |
| items: helmets with `damages_helmet` (the amount × 0.75), the wear of armor, the protection of enchantments, the immunity of enchantments, the totem of undying | Out of scope. | DMG-HIT-002, DMG-RED-003, DMG-DTH-001 |
| the attack of a player, the knockback of an attack, the kill credit, the sweep | `player-attack.md` (ATK-DMG-001 to ATK-DMG-005, ATK-KB-001 to ATK-KB-005, ATK-SWP-001, ATK-SWP-002, ATK-CRD-001 to ATK-CRD-004) | DMG-SRC-002, DMG-HIT-005 |
| the experience of a death | `experience.md` (XP-DRP-001 to XP-DRP-003) | DMG-DTH-001 step 4 |
| the drops that a mob type adds beside its loot table, also equipment | out of scope; DMG-DEV-005 lists them, `mob-animals.md` states the saddle (ANIM-DROP-004), `player-death.md` states the drop of a player (PLD-DRP-001 to PLD-DRP-006) | DMG-DTH-001 step 4 |
| effects as a system: `resistance`, `absorption`, `fire_resistance`, and the effects that act on a hit | `status-effects.md` (EFX-ACT-001 to EFX-ACT-011) | DMG-RED-002, DMG-RED-004 |
| fire, lava, drowning, freezing, suffocation, the void and the world border | `environment-damage.md` (ENV-FIR-001 to ENV-BRD-002) | DMG-HIT-001, DMG-PLR-001 |
| the inside actions that damage: cactus, campfire, sweet berry bush, fire, lava cauldron | `environment-damage.md` (ENV-CTC-001 to ENV-CTC-004) | PHY-RCH-007 |
| starvation | `hunger.md` (HNG-STV-001, HNG-STV-002) | DMG-HIT-001 |
| explosion damage and explosion knockback | `explosions.md` (EXP-DMG-001 to EXP-DMG-003, EXP-KNB-001) | DMG-SRC-002, DMG-PLR-003 |
| the damage of an arrow and of a snowball | `projectiles.md` (PRJ-ENT-001 to PRJ-ENT-007, PRJ-SNW-001 to PRJ-SNW-003) | DMG-SRC-002 |
| entity types with an own hit procedure: `armor_stand`, `ender_dragon`, `squid`, `glow_squid`, and others | their behaviour is type data of a later document | the entity type data |
| the difficulty scale of a hit on a mob | DMG-PLR-003 states the rule for a player only | DMG-PLR-003 |
| impulses, for example a wind charge, that cancel the fall damage of the launch | the farm has no impulse | DMG-FALL-001 |
| the death of a player: respawn, the death screen, `player_combat_kill`, the drop of the inventory | `player-death.md` (PLD-DTH-001 to PLD-RST-004) | DMG-DTH-001 |
| the natural regeneration of a player, food and exhaustion | `hunger.md` (HNG-REG-001 to HNG-REG-005, HNG-EXH-001 to HNG-EXH-007) | DMG-NET-005 |
| the save of the health and of the dying state of a player | `persistence.md` (SAVE-PLAYER-001); no document saves a mob | DMG-DTH-004 |
| game events (`entity_damage`, `entity_die`) | no farm block hears them | DMG-DTH-002 |
| the scoreboard criteria of damage and death | no farm mechanic uses them | DMG-DTH-001 step 1 |

## 13. Intentional deviations

### DMG-DEV-001: Crowd deaths in the order of the order keys

- **Rule:** DMG-CRW-002.
- **Reference:** the reference ticks the entities in the order of its tick list. A death removes
  the entity from the count of each entity that ticks later in the same tick.
- **Reason:** the apply step applies the hits of the sorted queue in the order of the order key of
  the target (PHY-CMP-015). Thus the deaths of a crowd do not depend on the thread count or on the
  order of the births.
- **Visible to the client:** yes, as the choice of the entity that dies. The count uses the boxes
  from the start of the tick (PHY-DEV-004). Thus the number of crowd deaths in one tick can also
  differ, also when no other hit kills an entity of the crowd. The rate of the crowd deaths over
  many ticks is the same.
- **Bug reference:** none.
- **Test:** for a crowd that no other hit kills, a differential test compares the rate of the
  crowd deaths and the distribution of the ticks of the deaths. It does not compare the number of
  deaths in one tick, and it does not compare which entity dies.

### DMG-DEV-002: Own hits after the tick of the entity

- **Rule:** DMG-ORD-002.
- **Reference:** the reference applies each own hit at its step in the tick of the entity. The hits
  of the block effects step apply at step 8, and the freezing hit applies after them. The crowd hit
  applies at step 9, before the pushes.
- **Reason:** each hit goes through the sorted queue, so a user of the library can change or
  cancel it. The velocity is the same while the damage types of these hits have the tag
  `no_knockback`. DMG-DEV-003 records the inside effects after a death. DMG-DEV-004 records the
  order of the own hits and the hits of other entities.
- **Visible to the client:** the velocity, only with a data pack that removes the tag
  `no_knockback` from the damage type of an own hit, for example `fall` or `cramming`. Then the
  knockback of such a hit applies after the push of the tick, not before it. The velocity after
  the tick can differ.
- **Bug reference:** none.
- **Test:** a differential test with such a data pack compares the health. It does not compare the
  velocity, the position or the packets that carry them, for example `set_entity_motion`.

### DMG-DEV-003: Inside effects after a death by an own hit

- **Rule:** DMG-ORD-002.
- **Reference:** the reference applies each own hit at its step. A death in step 8 stops the inside
  effects that follow in that step (ENV-FIR-010). The death can come from the hit of the step
  action or from an inside hit.
- **Reason:** an own hit applies after the tick of the entity, in the apply step (PHY-CMP-015). The
  tick does not know of the death. Thus the inside effects that follow the hit in the same tick
  still run on the entity that then dies. Examples are an ignition, an extinguish and the freeze of
  powder snow. mcrs does not preview the own hits, and it does not stop the tick early. A preview
  cannot know which hit a user of the library cancels before the apply step.
- **Visible to the client:** yes. In the death tick, the burning flag, the fire ticks and the frozen
  ticks of the dying entity can differ. In the next tick, the dying entity does its block effects
  step again (DMG-DTH-004), and it gets the effects that the reference gives. The fire ticks and the
  frozen ticks carry over from tick to tick (ENV-FIR-002, ENV-FRZ-002). Thus their difference can
  stay after the death tick, until the counters reach the same limit.
- **Bug reference:** none.
- **Test:** a differential test that compares the flags of a dying entity uses this entry. From the
  death tick on, it accepts a difference of the burning flag, the fire ticks and the frozen ticks.

### DMG-DEV-004: Hits of other entities in the order of the writer key

- **Rule:** DMG-ORD-002.
- **Reference:** the reference applies the hits on one target in the order of its tick list. An
  entity that ticks before the target hits it before the own hits of the target. An entity that
  ticks after the target hits it after them. Example: an entity B ticks after the target X, and B
  attacks X in that tick. X lands on magma in the same tick. The `hot_floor` hit of X is the full
  hit. The attack of B is then a partial hit or a rejected hit.
- **Reason:** in mcrs, the apply step orders the hits by the writer key (PHY-CMP-015). Let B have a
  lower UUID than X. Then the attack of B applies first and is the full hit. The `hot_floor` hit and
  the fall hit of X are then partial hits or rejected hits. The tick list of the reference depends
  on the order of the births and the loads. The writer key is total and fixed.
  Thus, for the writes that reach the same apply step, the result does not depend on the thread
  count.
  For a target that is not a player, a hit from an entity that ticks before the target sees the
  damage cooldown before the decrease of DMG-HIT-006 in the reference. In mcrs, it sees the
  cooldown after that decrease. `player-attack.md`, ATK-DEV-007, states the case of a player
  target. Example:
  the cooldown is 11 and the last amount is 10. In the reference, an external hit of 5 is rejected,
  and the own hit of 2 is then full: the health changes by 2. In mcrs, both hits see the cooldown
  10: the health changes by 5.
- **Visible to the client:** yes, when two writers hit one target in one tick. The damage type of
  `damage_event` and of the death can differ. Only a full hit gives knockback, `hurt_animation` and
  a hurt sound (DMG-HIT-005), so these can differ too. Without reductions, without the tag
  `bypasses_cooldown`, and with a cooldown other than 11 at the start of the tick, the health after
  the tick is the same (DMG-ORD-003).
- **Bug reference:** none.
- **Test:** when two writers hit one target in one tick without a reduction of armor or
  `resistance`, no damage type has the tag `bypasses_cooldown`, and the cooldown of the target is
  not 11 at the start of the tick, a differential test compares
  the health after the tick. Else it does not compare the health (DMG-ORD-003). It does not compare the damage type of `damage_event`, the knockback, the
  `hurt_animation` packet or the hurt sound of that tick.

### DMG-DEV-005: Loot inputs and drops that are absent

- **Rule:** DMG-DTH-001 step 4.
- **Reference:** the loot table of a mob reads more facts of the death and of the world. The game
  also adds drops beside the table.
- **Reason:** mcrs does not have all these inputs and drops yet. A predicate on an absent value
  fails (`predicates.md`, PRED-GEN-004).
- **Facts that mcrs has, but that the loot roll does not read yet:**
  - The environment attributes.
- **Facts that mcrs does not have yet:**
  - The equipment of a mob.
  - The age and the supporting block of a player. Thus a predicate on them fails for a player.
  - The baby state. Thus each mob drops loot as an adult.
  - The colour and the sheared state of a sheep. Thus a sheep drops no wool.
  - The player record of `player-attack.md`, ATK-CRD-001, and its time window. The last damage
    player is present only when a player is the causing entity of the hit that kills.
  - The scores and the command storage.
  - The size of a slime or a magma cube, and the variant of a frog. Thus the conditions on them
    fail.
- **Other gaps:**
  - The roll does not apply `furnace_smelt` (LOOT-MOD-017). Thus the meat of a burning mob drops
    raw.
  - The luck of the last damage player is not an input of the roll.
  - The server does not read a loot table or a loot table seed from the saved data of one mob on
    disk. `/summon` reads `DeathLootTable` and `DeathLootTableSeed`.
  - A player rolls no loot table of its own at its death.
  - The drops that a type adds beside its table are absent: the worn and held equipment, a carried
    block and a carried inventory. The item in the mouth of a fox and the star of the wither are
    also absent.
  - The effects of the killer on the drops are absent. A charged creeper gives no head. A villager
    that is converted at its death still drops.
- **Visible to the client:** yes. The stacks of a death can differ.
- **Bug reference:** none.
- **Test:** a differential test of loot uses an adult mob that had no
  earlier hit by a player. It does not compare the wool. Until the roll applies `furnace_smelt`, it
  does not compare the drops that this function changes on a burning mob.

## 14. Unresolved

- **U1.** No artefact gives the hurt sound, the death sound or the fall sounds of each entity type.
  DMG-NET-007 gives the values of the farm. A later document must give the table.
- **U3.** Some types have an own hit procedure (section 12). D8 shows `armor_stand`, `squid`,
  `glow_squid` and `ender_dragon` as immune to each type, because their procedures differ.
- **U4.** The damage tag `cannot_hurt_perching_ender_dragon` has the types `arrow`, `thrown`,
  `trident` and `wind_charge`. The own hit procedure of the ender dragon reads it. No rule states it.
- **U5.** The hoglin, the zoglin, the ravager and the player change the reaction of DMG-SHD-003
  step 2. No rule states these changes. The disable of a shield by an attack is also not stated.

## 15. Experiments

The experiments ran on a vanilla dedicated server. D1 to D15 ran through its console. D16 ran in
a probe scenario with two clients. D17 and D18 ran through the console, with one offline client
that answers only the keep-alive. D17 also used a data pack with a tick function. The rules cite
the experiments as D1 to D18.

| Id | Steps | Rules |
|----|-------|-------|
| D1 | Build a shaft of glass of 1 × 1 blocks on `honey_block`, `stone` and `hay_block`. Summon a zombified piglin `d` blocks above the top of the floor, for `d` = 3, 4, 24, 50, 78 and 78.0625. Wait 8 seconds. Read `Health`. | DMG-FALL-002, DMG-FALL-004 |
| D2 | Set `fall_damage` to false. Drop a zombified piglin 10 blocks onto stone. Read `Health`. | DMG-FALL-002, DMG-PLR-001 |
| D3 | Freeze the tick. Hit a zombified piglin, a zombie and three pigs with `/damage` of `cactus` and `cramming`. Give one pig `absorption` 0 and one pig `resistance` 0 before. Read `Health`, `HurtTime` and `AbsorptionAmount` after each tick. | DMG-HIT-003, DMG-HIT-004, DMG-HIT-006, DMG-RED-001, DMG-RED-002, DMG-RED-004 |
| D4 | Freeze the tick. Kill a zombified piglin with `/damage … 100 minecraft:generic`. Step one tick at a time. Read `DeathTime` and `Health` by UUID, and test `@e`. | DMG-DTH-003, DMG-DTH-004 |
| D5 | Put a pig, a zombie and a zombified piglin in cells of 1 × 1 blocks on `magma_block`. Step 130 ticks. Read `Health` and `HurtTime` after each tick. | DMG-HOT-001, DMG-HIT-006 |
| D6 | Put 25 or 30 zombified piglins in a cell of 1 × 1 blocks on `honey_block`. Step 200 ticks. Read the `Health` of each entity after each tick. Repeat with `max_entity_cramming` 26 and 0, and with `NoAI`. | DMG-CRW-001, DMG-CRW-002, DMG-CRW-003 |
| D7 | Repeat D6 with `Health:5f` for 40 ticks, and with `max_health` 1000 and `Health:1000f` for 400 ticks. | DMG-CRW-002, DMG-CRW-003 |
| D8 | For each entity type, summon it with `NoAI` and `NoGravity`. Read the base value of each attribute of DMG-ATT-002 with `/attribute … base get`, and `Health`. Do a `/damage` of `fall`, `hot_floor`, `cramming` and `player_attack` with the amounts 0.001, 0.002, 0.003 and 0.004, so that the cooldown accepts each one. Record each reply "invulnerable". | DMG-ATT-001, DMG-ATT-003 |
| D9 | Join the server with an offline client that answers only the keep-alive, the teleport and the chunk batches. Run D1 (13 blocks onto honey), D5 for a pig, the kills and the hits of D3 near the player, and hits on the player. Record the clientbound packets 1, 25, 34, 43, 48, 69, 78, 101, 103, 106 and 119. | section 9 |
| D10 | With the client of D9, drop a zombie 10 blocks onto magma. Record the packets and read `Health`. | DMG-ORD-001 |
| D11 | Hit the player of D9 with `/damage Probe 1 minecraft:mob_attack by <piglin>`. Record the packets. | DMG-NET-001, DMG-NET-006 |
| D12 | Drop a zombified piglin 10 and 24 blocks onto a bed, `slime_block`, `powder_snow`, `pointed_dripstone` and `icicle` with the tip up, and `shelf_mushroom`. Read `Health` after 6 seconds. | DMG-FALL-004, DMG-FALL-005 |
| D13 | With the client of D9, hit a zombified piglin with `cramming` 6, then kill it with `cramming` 100. Decode each `sound` packet by the registry `minecraft:sound_event`. | DMG-NET-003, DMG-NET-007 |
| D14 | Freeze the tick. Kill a pig with `/damage … 100 minecraft:generic`. Put a pig with `Health:1f` on `magma_block` in a cell of 1 × 1 blocks, and summon a pig with `Health:1f` inside `stone`. Step one tick at a time. Read `Health` and `DeathTime` by UUID. The pig of the command has the death time 1 after the first step and is gone after the 20th step. The pig on magma dies in the second step with the death time 0, has 1 after the third step and is gone after the 22nd step. The pig in the stone dies in the first step with the death time 1. | DMG-DTH-003 |
| D15 | Freeze the tick. Summon 25 pigs into each of two cells of 1 × 1 blocks on `honey_block`, with `max_entity_cramming` 24. Kill one pig of the first cell with `/damage … 100 minecraft:generic`. Step 18 ticks. Read `Health` of each pig. In the first cell, each of the 24 live pigs keeps 10 health. In the second cell, each pig took at least one crowd hit. | DMG-CRW-002 |
| D16 | Join two clients A and B, and put B in survival mode. Set `natural_health_regeneration` to false. Summon a pig with `NoAI`. Freeze the tick. Hit B and the pig with `/damage … 2 minecraft:generic`. Wait 2.5 seconds, read `HurtTime`, and hit both again. Then kill both. Wait for `remove_entities` for B at A, then wait 2.5 seconds more. Read the pig by UUID. The hurt time of B is 0, and the second hit on B is accepted. The hurt time of the pig stays 10, and the second hit on the pig is rejected. A receives `remove_entities` for B. The pig stays in the world with health 0 and the death time 0. The scenario is `tools/mcrs_minecraft_probe/scenarios/frozen_health.json`, and the trace is `tools/mcrs_minecraft_probe/traces/frozen_health.json`. | DMG-PLR-002, DMG-DTH-003, `command-tick.md` CMD-TICK-012 |
| D17 | Join a client P in survival mode, set `natural_health_regeneration` to false, and summon a pig with `NoAI` near P. Add a data pack whose tick function counts the ticks, then reads `Health` and `HurtTime` of P and of the pig, then acts at set counts. In tick 20, fill the two blocks of P and the block of the pig with stone. Both blocks of P keep its pose, so its eye stays in the stone. In tick 21, clear the blocks, and from tick 21 to 40 hit P and the pig with `/damage … 1 minecraft:generic` in each tick. In tick 60, hit both with `/damage … 2 minecraft:generic`, then fill the blocks with stone until tick 72. P takes the wall hit in tick 20 and the first accepted function hit in tick 31. The pig takes them in tick 20 and in tick 30. After the function hit in tick 60, P takes the first accepted wall hit in tick 69, and the pig in tick 70. | DMG-PLR-002, DMG-HIT-006 |
| D18 | After D17, summon a pig with `NoAI` and `Health:0f`. In the same console batch, hit it with `/damage … 2 minecraft:generic`, and read `Health`, `HurtTime` and `DeathTime`. After 0.4 seconds, read `DeathTime` and hit it again. After 2 seconds, test for the pig and for item entities. Record the packets of the pig at the client of D17. Both hits fail with the reply of an invulnerable target. The health and the hurt time stay 0, and the death time counts. The client gets no `damage_event`, no entity event 3 and no change of the pose. It gets the entity event 60 and `remove_entities` about 1 second after the summon. No item entity exists. | DMG-DTH-006, DMG-HIT-001 |
