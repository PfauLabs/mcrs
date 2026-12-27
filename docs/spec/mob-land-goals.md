# The goals of the land mobs

Version: see `assets/minecraft/version.json`.

| Field | Value |
|-------|-------|
| Entity types | `spider`, `cave_spider`, `creeper`, `polar_bear`, `iron_golem`, `mooshroom`, `zombie`, `husk`, `drowned`, `skeleton`, `stray`, `zombified_piglin` |
| Data | the data pack of the server jar, the attribute fixture of LGOAL-TYPE-001 |

This document states which goals these mobs have, and what an observer sees of each goal. An
observer is a player, a farm, a vanilla client or a test.

`mob-goals.md` (prefix `GOAL`) states the goal framework, the controls and the shared passive goals.
`mob-combat-goals.md` (prefix `CGOAL`) states the shared combat goals. `entity-ai-timing.md` (prefix
`AIT`) states when each part of the AI runs. `pathfinding.md` (prefix `PATH`) states the path search
and the path follower. This document states only the differences of these types and the goals that no
other document states.

## 0. Conventions

### 0.1 Terms

- The terms of `mob-goals.md`, section 0.1, and of `mob-combat-goals.md`, section 0.1, apply.
- **Monster kind**: an entity of one of the types `spider`, `cave_spider`, `creeper`, `zombie`,
  `husk`, `drowned`, `skeleton`, `stray` or `zombified_piglin`.
- **Zombie kind**: an entity of the type `zombie`, `husk`, `drowned` or `zombified_piglin`.
- **Skeleton kind**: an entity of the type `skeleton` or `stray`.
- **Cub**: a baby polar bear.
- **Light value**: the number `L` of a block position (LGOAL-LIGHT-001).
- **Light value of a mob**: `L` of the block position of its eye point.
- **Plain stroll**: the stroll goal of LGOAL-BEAR-003.
- **Sky darkness**: `trunc(15 - v)`, where `v` is the dimension value of the environment attribute
  `gameplay/sky_light_level`.
- **Bright outside**: true when the dimension type has no fixed time and the sky darkness is less
  than 4.
- **Under open sky**: a block position is under open sky when its sky light is 15.
- **Difficulty id**: 0 for `peaceful`, 1 for `easy`, 2 for `normal`, 3 for `hard`
  (`difficulty.md`).

### 0.2 Provenance, kind, confidence and fidelity

The labels of `mob-goals.md`, sections 0.2 and 0.3, apply.

### 0.3 ID prefix

| Prefix | Subject |
|--------|---------|
| `LGOAL-TYPE` | type data that the goals read |
| `LGOAL-ALL` | rules for each type of this document |
| `LGOAL-LIGHT` | the light value, and its use |
| `LGOAL-PATH` | path costs and path flags |
| `LGOAL-WATER` | water behaviour of a mob that cannot float |
| `LGOAL-DIFF` | the local difficulty |
| `LGOAL-DAY` | the fire of daylight |
| `LGOAL-SPD` | spider and cave spider |
| `LGOAL-CRP` | creeper |
| `LGOAL-BEAR` | polar bear |
| `LGOAL-MOOSH` | mooshroom |
| `LGOAL-GOLEM` | iron golem |
| `LGOAL-ZOM` | zombie and husk, and the goals of each zombie kind |
| `LGOAL-DRW` | drowned |
| `LGOAL-PIG` | zombified piglin |
| `LGOAL-SKEL` | skeleton and stray |
| `LGOAL-DEV` | intentional deviations |

### 0.4 Scope and the column "Needs"

In scope:

- the goal list and the target list of the twelve types, with each goal that no other document
  states;
- the path costs, the path flags and the water behaviour;
- the work of a tick that changes a goal result: the light value, the swell of a creeper, the fire
  of daylight, the anger and the effect of a hit.

Out of scope: spawn, the equipment at spawn, conversions, reinforcements, riders and mounts, loot and
experience. An interaction of a player is also out of scope when no goal reads its result.

A goal list has a column "Needs". Each goal reads these things: the blocks, the positions of the
players, the damage record and the path search. The column names each further system that a goal
reads or writes:

| Name | System |
|------|--------|
| fluid | the fluid heights and the motion of an entity in a fluid (`entity-fluids.md`) |
| light | the block light and the sky light of the server (LGOAL-LIGHT-001) |
| clock | the environment attributes of the time and the weather (`environment-attributes.md`) |
| age | the age of a mob (ANIM-AGE-001) |
| love | the love state and the breed of an animal (`mob-animals.md`) |
| held item | the items that a player holds |
| target | the stored attack target and the melee hit (`mob-combat-goals.md`) |
| mobs | a query of other mobs by their type |
| anger | the anger state of a neutral mob (CGOAL-RESET-ANGER-001) |
| equipment | the items that the mob holds or wears |
| item use | the state of a mob that uses an item |
| projectile | the launch and the flight of a projectile |
| explosion | `explosions.md` |
| effects | status effects (`status-effects.md`) |
| fire | the fire ticks of an entity (ENV-FIR-003) |
| block change | a goal changes a block of the world |
| village | villagers, villages and points of interest |

## 1. Type data

**LGOAL-TYPE-001** (`black_box_confirmed`, semantic, confidence: high, fidelity: exact). The types
have these attribute bases and adult dimensions:

| Type | `max_health` | `movement_speed` | `follow_range` | `attack_damage` | `armor` | `step_height` | Width × height | Eye height |
|------|--------------|------------------|----------------|-----------------|---------|---------------|----------------|------------|
| `spider` | 16 | `0.3F` | 16 | 2 | 0 | 0.6 | `1.4F × 0.9F` | `0.65F` |
| `cave_spider` | 12 | `0.3F` | 16 | 2 | 0 | 0.6 | `0.7F × 0.5F` | `0.45F` |
| `creeper` | 20 | 0.25 | 16 | 2 | 0 | 0.6 | `0.6F × 1.7F` | `1.445F` |
| `polar_bear` | 30 | 0.25 | 20 | 6 | 0 | 0.6 | `1.4F × 1.4F` | `1.19F` |
| `iron_golem` | 100 | 0.25 | 16 | 15 | 0 | 1.0 | `1.4F × 2.7F` | `2.295F` |
| `mooshroom` | 10 | `0.2F` | 16 | none | 0 | 0.6 | `0.9F × 1.4F` | `1.3F` |
| `zombie`, `husk` | 20 | `0.23F` | 35 | 3 | 2 | 0.6 | `0.6F × 1.95F` | `1.74F` |
| `drowned` | 20 | `0.23F` | 35 | 3 | 2 | 1.0 | `0.6F × 1.95F` | `1.74F` |
| `zombified_piglin` | 20 | `0.23F` | 35 | 5 | 2 | 0.6 | `0.6F × 1.95F` | `1.79F` |
| `skeleton`, `stray` | 20 | 0.25 | 16 | 2 | 0 | 0.6 | `0.6F × 1.99F` | `1.74F` |

The knockback resistance of `iron_golem` is 1.0. That of each other type of the table is 0.

The attribute bases come from the fixture
`crates/data/entity/mcrs_minecraft_entity/tests/fixtures/vanilla/attributes.json`. The dimensions
come from the fixture
`crates/render/model/mcrs_minecraft_block_model/tests/fixtures/vanilla/entity_types.json`.

**LGOAL-TYPE-002** (`source_suggested`, semantic, confidence: medium, fidelity: exact). A cub has the
dimensions `0.7F × 0.7F` and the eye height `0.34375F`. A baby mooshroom has the baby dimensions of
the cow (ANIM-TYPE-001). The attribute bases of these babies are those of an adult.

**LGOAL-TYPE-003** (`source_suggested`, semantic, confidence: medium, fidelity: exact). A baby of a
zombie kind has these values:

- the dimensions `0.49F × 0.98F`;
- the eye height `0.775F` for `zombie` and `drowned`, `0.825F` for `husk` and `0.78F` for
  `zombified_piglin`;
- a transient modifier `baby` of `movement_speed`, with the amount 0.5 and the operation
  `add_multiplied_base`.

## 2. Rules for each type

**LGOAL-ALL-001** (`source_suggested`, semantic, confidence: medium, fidelity: exact). A goal list
of this document has the priorities and the order of its rows (GOAL-FRM-001, GOAL-FRM-002). A target
list has them too. Each goal of these lists permits an interrupt. Each goal of a target list holds
the flag `target`, except the reset of universal anger (CGOAL-RESET-ANGER-005). The twelve types use
the default head turn speed, pitch limit and head yaw limit. The idle time rules of GOAL-STR-004
apply to the twelve types.

**LGOAL-ALL-002** (`source_suggested`, semantic, confidence: medium, fidelity: exact). "Look at a
player with the range `R`" is the look goal of GOAL-LKP-001 and GOAL-LKP-002. `R` replaces each
range of 6 in those rules. Thus the query takes a player within `max(R × v, 2)`, and the goal
continues while the squared feet distance is at most `R²`.

**LGOAL-ALL-003** (`source_suggested`, semantic, confidence: medium, fidelity: exact). The tables of
this document use these short forms:

| Form | Meaning |
|------|---------|
| float | the float goal (GOAL-FLT-001) |
| look around | the goal of GOAL-LKR-001 |
| stroll, `m` | the stroll goal (GOAL-STR-001, GOAL-STR-002) with the speed modifier `m` |
| melee, `m`, follow | the melee goal (CGOAL-MELEE-001 to 008) with `m` and the option "follow a target that it does not see" |
| avoid `E`, `D` | the avoid goal (CGOAL-AVOID-001 to 005) with the type `E`, the distance `D`, `m1 = 1.0` and `m2 = 1.2` |
| hurt-by | the goal of CGOAL-HURT-002 and CGOAL-HURT-003 |
| nearest `S` | the goal of CGOAL-NEAR-004 with the type set `S`. The interval is 10 and the follow scale is 1, unless the row gives another value |

**LGOAL-ALL-004** (`source_suggested`, semantic, confidence: medium, fidelity: distribution). Three
variants of the random position searches:

- The **toward search** `Dt(h, v, p)` is CGOAL-AVOID-003 with the direction from the mob to the
  point `p`, not away from it.
- The **land toward search** `Lt(h, v, p)` draws its offsets as `Dt(h, v, p)` does. It then uses the
  steps of the land search (GOAL-POS-003) for each try.
- The **land away search** `La(g, h, v, p)` draws its offsets as CGOAL-AVOID-003 does, with one
  change. The length is `(g + (h - g) × sqrt(u2)) × sqrt(2)`. A try fails when `|dx| > h` or
  `|dz| > h`. It then uses the steps of the land search.

The length can be negative. When `h` is less than 0, each try fails, and `La` gives no result.

## 3. The light value

**LGOAL-LIGHT-001** (`source_suggested`, semantic, confidence: medium, fidelity: exact). The light
value `L` of a block position is `lerp(a, c, 1)`, in f32, with `a`, `c` and `l` as GOAL-POS-004
defines them. In a dimension with the ambient light 0, for example the overworld, `L > 0.5` is true
exactly when `l` is 12 or more.

**LGOAL-LIGHT-002** (`source_suggested`, semantic, confidence: medium, fidelity: exact). The walk
value of a candidate `p` for a monster kind is `0.5 - L(p)`. Thus a random position search of a
monster kind (GOAL-POS-002, GOAL-POS-003) selects the darkest of its candidates.

**LGOAL-LIGHT-003** (`source_suggested`, semantic, confidence: medium, fidelity: exact). In each tick
of a living monster kind, the idle time increases by 2 when the light value of the mob is more than
0.5. This is in addition to the 1 of GOAL-STR-004. The increase of 2 occurs also for a mob with
`NoAI:1b`.

Thus a monster in bright light with no player within 32 blocks starts no stroll after the 33rd AI
step that follows the last reset. Its idle time also reaches the limit of the random despawn sooner
(AIT-VAN-020).

**LGOAL-LIGHT-004** (`design`, semantic, confidence: medium, fidelity: exact when `l` is 0 at each
position that a rule reads and the ambient light is 0, else envelope). A server without light on the
server side takes `L = 0` for each rule of this document that reads `L`. Thus all candidates of a
monster kind have the same walk value, and the first successful try wins. The idle time increases by
1 in each AI step.

## 4. Path costs, path flags and water

**LGOAL-PATH-001** (`source_suggested`, semantic, confidence: medium, fidelity: exact). These are the
rows of the malus table (PATH-MAL-001, PATH-MAL-002) of the twelve types:

| Entity type | Path type | Malus |
|-------------|-----------|-------|
| `polar_bear`, `mooshroom` | `FIRE_IN_NEIGHBOR` | 16 |
| `polar_bear`, `mooshroom` | `FIRE` | -1 |
| `drowned` | `WATER` | 0 |
| `zombified_piglin` | `LAVA` | 8 |

Each other combination uses the default malus of the path type. Thus the `WATER` malus of each type
except `drowned` is 8.

**LGOAL-PATH-002** (`source_suggested`, semantic, confidence: medium, fidelity: exact). The
navigation of the twelve types has these differences from PATH-NOD-010:

| Type | Navigation | `can_float` | `can_open_doors` |
|------|------------|-------------|------------------|
| `spider`, `cave_spider` | wall climber (LGOAL-SPD-006) | true | false |
| `creeper`, `polar_bear`, `mooshroom` | ground | true | false |
| `iron_golem`, `skeleton`, `stray` | ground | false | false |
| `zombie`, `husk`, `zombified_piglin` | ground | false | the door break flag (LGOAL-ZOM-007) |
| `drowned` | amphibious | false | the door break flag |

The other flags have their defaults. An amphibious navigation ignores each write of `can_float`. It
accepts a destination when the block below it is not air.

**LGOAL-WATER-001** (`source_suggested`, semantic, confidence: medium, fidelity: exact). A mob whose
`can_float` flag is false jumps in a fluid with more lift. When FLD-PHY-006 selects the fluid jump
for such a mob, the jump adds 0.3 to `v.y`, not `0.04F`. This applies to each mob of that kind, not
only to the types of this document.

**LGOAL-WATER-002** (`source_suggested`, semantic, confidence: medium, fidelity: exact). A mob with
no float goal does not swim up of its own accord. It sinks to the floor and walks there. It gets a
jump in the fluid only when its move control asks for a jump (PATH-MOV-002, step 5).

## 5. Local difficulty and the fire of daylight

**LGOAL-DIFF-001** (`source_suggested`, semantic, confidence: medium, fidelity: exact). The effective
difficulty `e` of a block position, in f32, is 0 in the difficulty `peaceful`. Else it has these
inputs:

- `T`: the time of the clock `overworld`, in ticks;
- `H`: the value `InhabitedTime` of the chunk of the position;
- `n`: the moon factor of the environment attribute `visual/moon_phase` at the position. It is 1 for
  a full moon and 0 for a new moon. It changes by 0.25 for each phase between them.

When the chunk is not loaded, `H` and `n` are 0. Then:

1. `g = clamp((T - 72000) / 1440000, 0, 1) × 0.25`.
2. `l = clamp(H / 3600000, 0, 1) × k + clamp(n × 0.25, 0, g)`, where `k` is 1 in `hard` and 0.75
   else. In `easy`, multiply `l` by 0.5.
3. `e = id × (0.75 + g + l)`, where `id` is the difficulty id.

The special multiplier `s` is 0 when `e < 2`, 1 when `e > 4`, and else `(e - 2) / 2`.

**LGOAL-DAY-001** (`source_suggested`, semantic, confidence: medium, fidelity: distribution). A
living mob whose type is in the entity type tag `burn_in_daylight` does this test in each tick, also
with `NoAI:1b`. Of the types of this document, the tag holds `zombie`, `drowned`, `skeleton` and
`stray`. It does not hold `husk` or `zombified_piglin`. The mob burns in this tick when all these
conditions are true:

- the environment attribute `gameplay/monsters_burn` at its position is true;
- the light value `L` of the mob is more than 0.5;
- a random float `u` in `[0, 1)` gives `u × 30 < (L - 0.4) × 2`;
- the mob is not in water and not in rain;
- the mob is not in powder snow, and was not in it in the previous tick;
- the block position of the eye point is under open sky.

The data pack gives the attribute its day track. In the overworld it is true from the day time
23460 to the day time 12542.

**LGOAL-DAY-002** (`source_suggested`, semantic, confidence: medium, fidelity: distribution). The
result of a burn depends on the head slot:

- the slot is empty: ignite the mob for 8 seconds (ENV-FIR-003);
- the slot holds an item with durability: add a random integer from 0 to 1 to the damage of the item.
  The item can break. The mob does not ignite;
- the slot holds an item with no durability: nothing occurs.

## 6. Spider and cave spider

**LGOAL-SPD-001** (`source_suggested`, semantic, confidence: medium, fidelity: exact). The spider and
the cave spider have this goal list:

| Priority | Goal | Flags | Parameters | Needs |
|----------|------|-------|------------|-------|
| 1 | float | jump | | fluid |
| 2 | avoid `armadillo`, 6 | move | filter: the armadillo is not scared | mobs |
| 3 | leap (CGOAL-LEAP-001) | jump, move | `y0 = 0.4F` | target |
| 4 | spider melee (LGOAL-SPD-004) | move, look | `m = 1.0`, follow | target, light |
| 5 | stroll | move | `m = 0.8` | light (LGOAL-LIGHT-002) |
| 6 | look at a player | look | range 8 | |
| 6 | look around | move, look | | |

The two types have no panic goal. Thus a hit does not make them flee.

**LGOAL-SPD-002** (`source_suggested`, semantic, confidence: medium, fidelity: exact). The target
list is this:

| Priority | Goal | Parameters | Needs |
|----------|------|------------|-------|
| 1 | hurt-by | no ignored type, no alert | target |
| 2 | nearest players (LGOAL-SPD-003) | must see | target, light |
| 3 | nearest `iron_golem` (LGOAL-SPD-003) | must see | target, light, mobs |

**LGOAL-SPD-003** (`source_suggested`, semantic, confidence: medium, fidelity: exact). The start
condition of the two nearest goals first reads the light value of the spider. When it is 0.5 or more,
the condition is false, and the goal draws no gate. The continue condition does not read the light.
The hurt-by goal does not read the light.

**LGOAL-SPD-004** (`source_suggested`, semantic, confidence: medium, fidelity: distribution). The
spider melee goal is the melee goal with two changes:

- The start condition is false while the spider has a passenger.
- The continue condition first reads the light value. When it is 0.5 or more, the goal draws a random
  integer from 0 to 99. When the integer is 0, the goal sets the attack target to none and stops.
  Else the shared continue condition applies.

Thus a spider that the light reaches drops its target in one full evaluation of 100 on average.

**LGOAL-SPD-005** (`source_suggested`, client agreement, confidence: medium, fidelity: exact). After
the movement of each tick, the server sets the climb flag of a spider to its horizontal collision
flag (PHY-GRV-020). While the flag is true, the spider climbs. A `cobweb` does not slow a spider.

**LGOAL-SPD-006** (`source_suggested`, semantic, confidence: medium, fidelity: exact). The wall
climber navigation is the ground navigation with these additions:

- It keeps a goal block: the block position of the destination of the last path request. For an
  entity target, it is the block position of the entity at the request.
- A request to move to an entity that gives no path still keeps the goal block and the speed
  modifier. It reports success.
- A stop of the navigation does not clear the goal block.
- In each tick with no path or a path that is done, the navigation reads the goal block. It forgets
  the block when the block centre is less than the width of the mob from the feet point. It also
  forgets it when the mob is above the block, and the same test is true at the height of the mob.
- Else it gives the move control the bottom centre of the goal block, with the kept speed modifier
  (LGOAL-DEV-001).

Thus a spider walks straight at a wall below its goal and climbs it (LGOAL-SPD-005).

**LGOAL-SPD-007** (`source_suggested`, semantic, confidence: medium, fidelity: exact). After a melee
hit of a cave spider that the target accepts, a living target gets the effect `poison` with the
amplifier 0. The duration is 140 ticks in `normal` and 300 ticks in `hard`. In `easy` it gets no
effect.

## 7. Creeper

**LGOAL-CRP-001** (`source_suggested`, semantic, confidence: medium, fidelity: exact). The goal list
of the creeper is this:

| Priority | Goal | Flags | Parameters | Needs |
|----------|------|-------|------------|-------|
| 1 | float | jump | | fluid |
| 2 | swell (AIT-VAN-007) | move | | target, explosion |
| 3 | avoid `ocelot`, 6 | move | | mobs |
| 3 | avoid `cat`, 6 | move | | mobs |
| 4 | melee | move, look | `m = 1.0`, no follow | target |
| 5 | stroll | move | `m = 0.8` | light |
| 6 | look at a player | look | range 8 | |
| 6 | look around | move, look | | |

The creeper has no panic goal.

**LGOAL-CRP-002** (`source_suggested`, semantic, confidence: medium, fidelity: exact). The fall limit
of a creeper replaces the limit of PATH-NOD-008:

- with no attack target, it is 3;
- with an attack target, it is `floor((h - 1) + 3)` in f32, where `h` is the health.

Thus a creeper with the health 20 that has an attack target accepts a fall of 22 blocks on its path.

**LGOAL-CRP-003** (`source_suggested`, semantic, confidence: medium, fidelity: exact). The target
list is this:

| Priority | Goal | Parameters | Needs |
|----------|------|------------|-------|
| 1 | nearest players | must see | target |
| 2 | hurt-by | no ignored type, no alert | target |

A creeper never stores a `goat` as its target.

**LGOAL-CRP-004** (`source_suggested`, semantic, confidence: medium, fidelity: exact). AIT-VAN-007
states the swell goal and the swell counter. The goal is a per-tick goal. Its stop keeps the swell
direction. Thus the direction stays until another writer changes it. The counter and the direction
act in each tick of a living creeper, also with `NoAI:1b`.

**LGOAL-CRP-005** (`source_suggested`, semantic, confidence: medium, fidelity: exact). When the swell
direction is more than 0 and the counter is 0, before the counter changes, two things occur. The
creeper plays `entity.creeper.primed` with the volume 1.0 and the pitch 0.5. It sends the game event
`prime_fuse`.

**LGOAL-CRP-006** (`source_suggested`, semantic, confidence: medium, fidelity: exact). Each landing
from a fall of the distance `d` changes the counter `c` to `min(c + trunc(1.5 × d), F - 5)`. `F` is
the value `Fuse`. This is in addition to the fall damage.

**LGOAL-CRP-007** (`source_suggested`, semantic, confidence: medium, fidelity: exact). When the
counter reaches `F`, these steps occur in this order:

1. An explosion occurs at the feet point, with the creeper as its source. Its power is the value
   `ExplosionRadius`, 3 by default. A powered creeper has two times that power. The block effect is
   that of a mob, which the game rule `mob_griefing` controls (`explosions.md`).
2. When the creeper has status effects, a cloud of those effects appears at the feet point.
3. The status effects that act at a death act.
4. The server removes the creeper. It drops no death loot.

The cloud of step 2 has the radius 2.5 and the wait time 10. Its duration is 300 ticks. Its radius
decreases by `2.5 / 300` in each tick, and by 0.5 for each use. Its potion duration scale is 0.25.

**LGOAL-CRP-008** (`source_suggested`, client agreement, confidence: medium, fidelity: exact). The
entity data of a creeper has these entries:

| Entry | Type | Default | Meaning |
|-------|------|---------|---------|
| 16 | int | -1 | the swell direction |
| 17 | boolean | false | powered |
| 18 | boolean | false | ignited |

The save keeps `powered`, `Fuse` (short, default 30), `ExplosionRadius` (byte, default 3) and
`ignited`. A lightning strike sets `powered`. The counter is not saved.

**LGOAL-CRP-009** (`source_suggested`, semantic, confidence: medium, fidelity: exact). A player that
uses an item of the tag `creeper_igniters` on a creeper ignites it. The item loses 1 durability, or 1
item when it has no durability. The server plays `item.firecharge.use` for a `fire_charge` and
`item.flintandsteel.use` for each other item. The volume is 1.0. The pitch is uniform from 0.8 to 1.2.
An ignited creeper has the swell direction 1 in each tick.

**LGOAL-CRP-010** (`source_suggested`, semantic, confidence: medium, fidelity: exact). The melee hit
of a creeper does the swing of CGOAL-MELEE-007, step 1, and no other step. Thus it does no damage.

## 8. Polar bear

**LGOAL-BEAR-001** (`source_suggested`, semantic, confidence: medium, fidelity: exact). The goal list
of the polar bear is this:

| Priority | Goal | Flags | Parameters | Needs |
|----------|------|-------|------------|-------|
| 0 | float | jump | | fluid |
| 1 | bear melee (LGOAL-BEAR-007) | move, look | `m = 1.25`, follow | target |
| 1 | panic (GOAL-PNC-002, LGOAL-BEAR-002) | move | `m = 2.0` | age |
| 4 | follow an adult (GOAL-FOL-001) | none | `m = 1.25` | age |
| 5 | plain stroll (LGOAL-BEAR-003) | move | `m = 1.0` | |
| 6 | look at a player | look | range 6 | |
| 7 | look around | move, look | | |

A cub has the jump threshold 0 of GOAL-FLT-001, because its eye height is less than 0.4. A polar bear
has no food item and cannot breed.

**LGOAL-BEAR-002** (`source_suggested`, semantic, confidence: medium, fidelity: exact). The damage
type test of the panic goal depends on the age:

- a cub uses the tag `panic_causes`;
- an adult polar bear uses the tag `panic_environmental_causes`.

The goal reads the age each time it evaluates the start condition. Each other part of GOAL-PNC-002
and GOAL-PNC-003 applies. Thus a hit of a player makes a cub flee, and does not make an adult flee.
Fire, lava or a cactus makes both flee.

**LGOAL-BEAR-003** (`source_suggested`, semantic, confidence: medium, fidelity: distribution). The
plain stroll is GOAL-STR-001 with one difference in the destination. The destination is always the
result of the default search `D(10, 7)` (GOAL-POS-002). The goal does not make the water test of
GOAL-STR-002, and does not use the land search.

A player sees these results:

- A try in a solid block fails, because `D` does not move a candidate up. Thus on a slope the bear
  gets fewer destinations uphill than an animal with the stroll of GOAL-STR-002.
- A polar bear in water uses the range of 10 blocks, not the range of 15.
- The destination is never in water, because its `WATER` malus is 8. A path to the destination can
  cross water.

The walk value of a polar bear is that of an animal (GOAL-POS-004, GOAL-POS-006).

**LGOAL-BEAR-004** (`source_suggested`, semantic, confidence: medium, fidelity: exact). The target
list is this:

| Priority | Goal | Parameters | Needs |
|----------|------|------------|-------|
| 1 | bear hurt-by (LGOAL-BEAR-005) | | target, age |
| 2 | protect cubs (LGOAL-BEAR-006) | interval 20 | target, age, mobs |
| 3 | nearest players | must see, filter "angry at" (CGOAL-RESET-ANGER-004) | target, anger |
| 4 | nearest `fox` | must see, must reach, filter: the bear is not a cub | target, mobs, age |
| 5 | reset of universal anger (CGOAL-RESET-ANGER-005) | no alert | anger |

**LGOAL-BEAR-005** (`source_suggested`, semantic, confidence: medium, fidelity: exact). The bear
hurt-by goal is the hurt-by goal with no ignored type and no alert. When the bear is a cub at the
start, the goal does these further steps:

1. Alert the others (CGOAL-HURT-004). Only polar bears that are not cubs receive the alert.
2. Stop the goal. The stop sets the attack target of the cub to none.

**LGOAL-BEAR-006** (`source_suggested`, semantic, confidence: medium, fidelity: exact). The goal that
protects cubs is the nearest players goal with the follow scale 0.5 and no filter. Its start condition
has these parts in this order:

1. The bear is not a cub.
2. The start condition of CGOAL-NEAR-004 is true.
3. A cub is within the box of the bear grown by 8 on `x` and `z` and by 4 on `y`.

Thus an adult with a cub near it attacks a player within 10 blocks that it sees.

**LGOAL-BEAR-007** (`source_suggested`, semantic, confidence: medium, fidelity: exact). The bear melee
goal is the melee goal with `I = 20`. It replaces step 5 of CGOAL-MELEE-004. In each tick of the goal,
after the cooldown decreases:

- When the cooldown is 0, the target is in reach and the bear sees it: set the cooldown to 20, do the
  melee hit, and set the standing flag to false.
- Else, when the squared feet distance to the target is less than `(w + 3)²`, where `w` is the width
  of the target: when the cooldown is 0, set the standing flag to false and the cooldown to 20. Then,
  when the cooldown is 10 or less, set the standing flag to true and give the warning
  (LGOAL-BEAR-008).
- Else: set the cooldown to 20 and the standing flag to false.

The stop action sets the standing flag to false and then does the stop action of the melee goal.

**LGOAL-BEAR-008** (`source_suggested`, semantic, confidence: medium, fidelity: exact). The standing
flag is the boolean entity data entry 18. The bear keeps a warning timer that decreases by 1 in each
tick. A warning, when the timer is 0, plays `entity.polar_bear.warning` and sets the timer to 40.

**LGOAL-BEAR-009** (`source_suggested`, semantic, confidence: medium, fidelity: distribution). A polar
bear is a neutral mob. The anger duration is uniform from 400 to 780 ticks. The anger update
(CGOAL-RESET-ANGER-003) runs in each tick, with the option "stay angry" true.

**LGOAL-BEAR-010** (`source_suggested`, semantic, confidence: medium, fidelity: exact). The water drag
of a polar bear is `0.98F`, in place of the value of FLD-PHY-002.

## 9. Mooshroom

**LGOAL-MOOSH-001** (`source_suggested`, semantic, confidence: medium, fidelity: exact). The goal
list of the mooshroom is the goal list of the cow (GOAL-ANI-002), with the same priorities,
parameters and food items:

| Priority | Goal | Flags | Parameters | Needs |
|----------|------|-------|------------|-------|
| 0 | float | jump | | fluid |
| 1 | panic | move | `m = 2.0` | |
| 2 | breed | move, look | `m = 1.0` | love |
| 3 | tempt | move, look | `cow_food`, `m = 1.25` | held item |
| 4 | follow an adult | none | `m = 1.25` | age |
| 5 | stroll | move | `m = 1.0` | |
| 6 | look at a player | look | range 6 | |
| 7 | look around | move, look | | |

The mooshroom has no target list.

**LGOAL-MOOSH-002** (`source_suggested`, semantic, confidence: medium, fidelity: exact). The walk
value of a candidate `p` for a mooshroom is:

- 10, when the block below `p` is `mycelium`;
- else `L(p) - 0.5`.

A `grass_block` below a candidate gives no preference. A server without light on the server side uses
0.5 in place of `L(p) - 0.5`, as GOAL-POS-006 does for an animal.

## 10. Iron golem

The iron golem has no float goal and no panic goal. Thus it does not swim up in water, and a hit does
not make it flee.

### 10.1 Goal lists

**LGOAL-GOLEM-001** (`source_suggested`, semantic, confidence: medium, fidelity: exact). The goal
list of the iron golem is this:

| Priority | Goal | Flags | Parameters | Needs |
|----------|------|-------|------------|-------|
| 1 | melee | move, look | `m = 1.0`, follow | target |
| 2 | approach the target (LGOAL-GOLEM-004) | move | `m = 0.9`, within 32 | target |
| 2 | return to a village (LGOAL-GOLEM-005) | move | `m = 0.6` | village |
| 4 | village stroll (LGOAL-GOLEM-003) | move | `m = 0.6` | village, for the destinations near villagers |
| 5 | offer a flower (LGOAL-GOLEM-006) | move, look | | clock, mobs, equipment |
| 7 | look at a player | look | range 6 | |
| 8 | look around | move, look | | |

**LGOAL-GOLEM-007** (`source_suggested`, semantic, confidence: medium, fidelity: exact). The target
list is this:

| Priority | Goal | Parameters | Needs |
|----------|------|------------|-------|
| 1 | defend the village (LGOAL-GOLEM-008) | | target, village |
| 2 | hurt-by | no ignored type, no alert | target |
| 3 | nearest players | must see, filter "angry at" | target, anger |
| 3 | nearest hostile mobs | interval 5, no must see, filter: not a creeper | target, mobs |
| 4 | reset of universal anger | no alert | anger |

The hostile types of the row are these: `blaze`, `bogged`, `breeze`, `cave_spider`, `creaking`,
`creeper`, `drowned`, `elder_guardian`, `ender_dragon`, `enderman`, `endermite`, `evoker`,
`frostbite`, `ghast`, `giant`, `guardian`, `hoglin`, `husk`, `illusioner`, `magma_cube`, `parched`,
`phantom`, `piglin`, `piglin_brute`, `pillager`, `ravager`, `shulker`, `silverfish`, `skeleton`,
`slime`, `spider`, `stray`, `vex`, `vindicator`, `warden`, `witch`, `wither`, `wither_skeleton`,
`zoglin`, `zombie`, `zombie_villager` and `zombified_piglin`.

### 10.2 Movement goals

**LGOAL-GOLEM-002** (`source_suggested`, semantic, confidence: medium, fidelity: exact). The walk
value of each candidate for an iron golem is 0. Thus the first successful try of a random position
search wins.

**LGOAL-GOLEM-003** (`source_suggested`, semantic, confidence: medium, fidelity: distribution). The
village stroll holds the flag `move`. It is an evaluation goal.

- Start condition: no passenger controls the golem, a random integer uniform in `[0, 120)` is 0, and
  a destination exists. The goal does not test the idle time.
- Start action: request a path to the destination with the speed modifier `m` (GOAL-NAV-001).
- Continue condition: the golem has a path that is not done, and no passenger controls it.
- Stop action: clear the path.

The destination comes from these steps:

1. With a chance of 0.3, use `L(10, 7)` (GOAL-POS-003).
2. Else, with a chance of 0.7, try a villager first and then a point of interest. With a chance of
   0.3, try them in the opposite order.
3. A villager try selects a random villager that wants a golem, with its box in the box of the golem
   grown by 32. The result is `Lt(10, 7, p)`, with `p` the feet point of the villager.
4. A point of interest try selects a random village section within 2 sections on each axis. It then
   selects a random occupied point of interest within 8 blocks of the section centre. The result is
   `Lt(10, 7, p)`, with `p` the bottom centre of that block.
5. When both tries give no result, use `L(10, 7)`.

A server with no villages and no villagers always uses `L(10, 7)`. Thus a golem far from a village
still strolls. The chance of its start is half that of an animal.

**LGOAL-GOLEM-004** (`source_suggested`, semantic, confidence: medium, fidelity: distribution). The
approach goal is an evaluation goal with the flag `move`.

- Start condition: the attack target exists, its squared feet distance is at most 1024, and
  `Dt(16, 7, p)` has a result. `p` is the feet point of the target.
- Start action: request a path to that result with `m`.
- Continue condition: the path is not done, the target of the start is alive, and its squared feet
  distance is less than 1024.
- Stop action: forget the target.

**LGOAL-GOLEM-005** (`source_suggested`, semantic, confidence: medium, fidelity: distribution). The
return goal is the village stroll of LGOAL-GOLEM-003 with these changes:

- The start condition is false while the golem is in a village section or in a section next to one.
- The random integer of the gate is uniform in `[0, 5)`.
- The destination is `Dt(10, 7, p)`. `p` is the bottom centre of the centre of a section. That
  section is the nearest to a village among the sections within 2 of the golem, and nearer than its
  own section. With no such section there is no destination.

**LGOAL-GOLEM-006** (`source_suggested`, semantic, confidence: medium, fidelity: distribution). The
flower goal is an evaluation goal.

- Start condition: it is bright outside, a random integer uniform in `[0, 8000)` is 0, and a
  candidate exists. The candidate is the nearest entity of the tag `candidate_for_iron_golem_gift`
  in the box of the golem grown by 6, 2 and 6. It passes the non-combat test (CGOAL-NEAR-002) with
  the range 6.
- Start action: set a counter to 200 evaluation units. Send the entity event 11.
- Goal tick: look at the candidate with the head turn speed 30 and the pitch limit 30. Decrease the
  counter by 1.
- Continue condition: the counter is more than 0.
- Stop action: send the entity event 34. Then give the gift when all these conditions are true: the
  counter is 0; the type of the candidate is in the tag `accepts_iron_golem_gift`; its saddle slot is
  empty; its box intersects the same grown box. The gift puts a `poppy` in the saddle slot. That item
  always drops at the death of the candidate.

### 10.3 Target goals, attack and state

**LGOAL-GOLEM-008** (`source_suggested`, semantic, confidence: medium, fidelity: exact). The village
defence goal is an evaluation goal with the flag `target`. Its unseen rules are those of the base
(CGOAL-NEAR-003), with no must see.

- Start condition: a villager and a player exist such that the reputation of the player with the
  villager is -100 or less. The villager has its box in the box of the golem grown by 10, 8 and 10.
  The feet point of the player is in that box. Each passes the combat test with the range 64.
- Start action: set the attack target to that player. Then do the start action of the base.
- Continue condition and stop action: the base.

**LGOAL-GOLEM-009** (`source_suggested`, semantic, confidence: medium, fidelity: distribution). The
melee hit of an iron golem replaces CGOAL-MELEE-007, steps 2 and 3:

1. Send the entity event 4.
2. Let `a` be the value of `attack_damage`. When `trunc(a) > 0`, the amount is
   `a / 2 + r`, with `r` a random integer from 0 to `trunc(a) - 1`. Else the amount is `a`.
3. Hit the target with the damage type `mob_attack` and that amount.
4. When the hit is not rejected, add `0.4F × max(0, 1 - k)` to `v.y` of the target. `k` is its
   knockback resistance, or 0 for an entity that is not living.
5. Play `entity.iron_golem.attack`, also when the hit is rejected.

Thus an adult golem does from 7.5 to 21.5 damage.

**LGOAL-GOLEM-010** (`source_suggested`, semantic, confidence: medium, fidelity: distribution). When
an iron golem pushes a mob of a hostile type that is not a creeper, a random integer from 0 to 19 is
drawn. When it is 0, the golem sets that mob as its attack target.

**LGOAL-GOLEM-011** (`source_suggested`, semantic, confidence: medium, fidelity: exact). An iron golem
has these further properties:

- It cannot attack a creeper.
- A golem with `PlayerCreated:1b` cannot attack a player. This flag is bit 0 of the entity data entry
  16.
- It never loses air.
- It is a neutral mob. The anger rules of LGOAL-BEAR-009 apply.

## 11. Zombie and husk

### 11.1 Goal lists

**LGOAL-ZOM-001** (`source_suggested`, semantic, confidence: medium, fidelity: exact). The zombie and
the husk have this goal list:

| Priority | Goal | Flags | Parameters | Needs |
|----------|------|-------|------------|-------|
| 1 | break a door (LGOAL-ZOM-007), only with the door break flag | none | | block change, clock |
| 2 | spear (LGOAL-ZOM-010) | move, look | | target, equipment, item use |
| 3 | zombie melee (LGOAL-ZOM-004) | move, look | `m = 1.0`, no follow | target |
| 4 | trample a turtle egg (LGOAL-ZOM-009) | move, jump | `m = 1.0` | block change |
| 6 | cross a village (LGOAL-ZOM-008) | move | `m = 1.0` | village, clock |
| 7 | stroll | move | `m = 1.0` | light |
| 8 | look at a player | look | range 8 | |
| 8 | look around | move, look | | |

The two types have no float goal and no panic goal.

**LGOAL-ZOM-002** (`source_suggested`, semantic, confidence: medium, fidelity: exact). The target
list is this:

| Priority | Goal | Parameters | Needs |
|----------|------|------------|-------|
| 1 | hurt-by | no ignored type, with the alert of LGOAL-ZOM-003 | target, mobs |
| 2 | nearest players | must see | target |
| 3 | nearest `villager`, `wandering_trader` | no must see | target, mobs |
| 3 | nearest `iron_golem` | must see | target, mobs |
| 5 | nearest `turtle` | must see, filter: a baby turtle that is not in water | target, mobs, age |

**LGOAL-ZOM-003** (`source_suggested`, semantic, confidence: medium, fidelity: exact). The alert of a
zombie kind replaces the type set of CGOAL-HURT-004:

| Alerting mob | Receiving types |
|--------------|-----------------|
| `zombie` | `zombie`, `husk`, `drowned`, `zombie_villager`, `frostbite` |
| `husk` | `husk` |
| `drowned` | `drowned` |
| `zombified_piglin` | `zombified_piglin` |

Each other part of CGOAL-HURT-004 applies.

### 11.2 Attack

**LGOAL-ZOM-004** (`source_suggested`, client agreement, confidence: medium, fidelity: exact). The
zombie melee goal is the melee goal with a raise of the arms. It keeps a counter that the start
action sets to 0. After each goal tick, the counter increases by 1. The aggressive bit is true when
the counter is 5 or more and the attack cooldown is less than 10. Else it is false. The stop action
clears the bit.

**LGOAL-ZOM-005** (`source_suggested`, semantic, confidence: medium, fidelity: distribution). A
melee hit of a zombie, a husk or a drowned that the target accepts has these further effects. Each
needs an empty main hand.

- A burning attacker ignites the target with a chance of `e × 0.3`, for `2 × trunc(e)`
  seconds (LGOAL-DIFF-001).
- A husk gives a living target the effect `hunger` with the amplifier 0, for `140 × trunc(e)` ticks.

**LGOAL-ZOM-006** (`source_suggested`, semantic, confidence: medium, fidelity: exact). A baby of a
zombie kind has the speed modifier of LGOAL-TYPE-003. Its goal lists are those of an adult.

### 11.3 Doors

**LGOAL-ZOM-007** (`source_suggested`, semantic, confidence: medium, fidelity: distribution). The
door break flag is the save value `CanBreakDoors` of a zombie kind, false by default. A change of the
flag sets `can_open_doors` to the same value. While the flag is true, the goal list has the break door
goal at the priority 1. The goal is a per-tick goal with no flags.

- Start condition: all these conditions are true:
  - the horizontal collision flag of the mob is true, and it has a path that is not done;
  - a door position exists (see below), and the block there is a wooden door that a hand can open;
  - the game rule `mob_griefing` is true, the difficulty is `hard`, and the door is not open.
- Door position: examine the path nodes from the first node to the node that follows the next node.
  A node gives the position one block above it. Take the first such position that holds a door and
  is close. A close position has a horizontal squared distance of at most 2.25 from the mob to the
  block centre (LGOAL-DEV-002). With no such position, the door position is the block above the
  block position of the mob.
- Start action: set a break time to 0.
- Goal tick: with a chance of 1 in 20, send the level event 1019 and swing the arm when no swing
  runs. Add 1 to the break time. Send the block break progress `trunc(break time / 240 × 10)` when
  it changes. When the break time is 240 and the difficulty is `hard`, remove the door. Then send
  the level event 1021, unless the mob is silent. Send also the particles and the sound of a broken
  block.
- Continue condition: all these conditions are true: the break time is at most
  240; the door is not open; the centre of the door block is less than 2.0 from the position of the
  mob; the difficulty is `hard`.
- Stop action: send the block break progress -1.

### 11.4 Villages and turtle eggs

**LGOAL-ZOM-008** (`source_suggested`, semantic, confidence: medium, fidelity: distribution). The
village crossing goal is an evaluation goal with the flag `move`. It keeps a list of visited points of
interest. The start condition first removes the oldest entry when the list has more than 15.

- Start condition: all these conditions are true:
  - it is not bright outside;
  - the mob is at most 6 sections from a village;
  - a land search `L(15, 7)` has a result. A candidate in a village needs an unvisited occupied
    village point of interest within 10 blocks. Its walk value is minus the squared distance from
    the mob to that point. Each other candidate has the lowest value, and never wins;
  - such a point of interest `q` exists within 10 blocks of that result;
  - a path to `q` exists, with `can_open_doors` equal to the door break flag. When there is no path,
    a path to `Dt(10, 7, q)` exists.
- When a node of the path has a wooden door one block above it, request a path to the first such
  node. Keep that path. With no path, the condition is false.
- Start action: give the path to the navigation with `m`.
- Continue condition: the path is not done, and the centre of `q` is not less than
  `width + 4` from the position of the mob.
- Stop action: add `q` to the visited list when the path is done. Add it also when the
  centre of `q` is less than 4 from the position of the mob.

The goal restores `can_open_doors` to the door break flag after each path search (LGOAL-DEV-003).

**LGOAL-ZOM-009** (`source_suggested`, semantic, confidence: medium, fidelity: distribution). The egg
goal is a per-tick goal. It keeps a cadence counter, a try counter and a stay limit.

- Start condition: the game rule `mob_griefing` is true. When the cadence counter is more than 0,
  decrease it, and the condition is false. Else search a target. With a target, set the counter to
  10. With none, set it to `100 + ceil(r / 2)`, with `r` a random integer from 0 to 199. Thus the
  counter counts full evaluations.
- Target: a loaded `turtle_egg` block within home with two air blocks above it. The search examines
  the vertical offsets 0, 1, -1, 2, -2, 3, -3 from the block below the mob. For each offset it
  examines the square rings of the radius 0 to 23. The first hit wins.
- Start action: request a path to the point one block above the bottom centre of the target, with
  `m`. Set the try counter to 0. Set the stay limit to `1200 + a`. `a` is uniform from 0 to `b - 1`.
  `b` is uniform from 1200 to 2399.
- Goal tick: the mob has reached the target when the centre of the block above the egg is less than
  1.14 from its position. Then decrease the try counter. Else increase it, and request the path again
  when it is a multiple of 40.
- Continue condition: the try counter is from minus the stay limit to 1200, and the target is still a
  valid target.
- Stop action: set the fall distance of the mob to 1.0.

While the mob has reached the target, the goal tick also tramples. It takes the first egg block at
the block of the mob, below it, west, east, north, south or two below. It counts `n` from 0:

- When `n > 0`, set `v.y` to 0.3 and send three particles of the item `egg` above the egg.
- When `n` is even, set `v.y` to -0.3. When `n` is also a multiple of 6, play
  `entity.zombie.destroy_egg` with the volume 0.5 and the pitch 0.9 to 1.1.
- When `n > 60`, remove the egg block, send `poof` particles and play `entity.turtle.egg_break` with
  the volume 0.7 and the pitch 0.9 to 1.1.
- Add 1 to `n`.

### 11.5 Spear

**LGOAL-ZOM-010** (`source_suggested`, semantic, confidence: medium, fidelity: distribution). The
spear goal is an evaluation goal with the parameters charge speed 1.0, reposition speed 1.0, approach
distance 10 and turn distance 2. A spear is an item with the component `kinetic_weapon`.

- Start condition: the attack target exists, the main hand holds a spear, and the mob does not use an
  item.
- Start action: set the aggressive bit.
- Continue condition: the attack target exists, the main hand holds a spear, and the goal is not
  done.
- Stop action: clear the path, clear the aggressive bit and end the item use.

Each goal tick turns the mob and its look target to the attack target, at most 30 degrees. `d` is the
feet distance to the target, and `p` is its feet point. The goal tick then does these steps:

1. Before the charge: when `d > 10`, request a path to the target with the reposition speed, and end
   the goal tick. Else start to use the spear, and set a use counter to `ceil(t / 2)`. `t` is the sum
   of `delay_ticks` and `damage_conditions.max_duration_ticks` of the component.
2. When the use counter is more than 0, decrease it. When it reaches 0, end the item use and start
   the retreat. Set the retreat point `La(max(0, 9 - d), max(1, 11 - d), 7, p)`.
3. The goal is done in the 50th goal tick of the retreat. The tick of step 2 is the first.
4. With a retreat point, request a path to it with the reposition speed. When that path is done: in
   the retreat, the goal is done. Else forget the point.
5. With no retreat point, request a path to the target with the charge speed. When `d < 2` or the
   path is done, set the retreat point `La(6 - d, 7 - d, 7, p)`.

The damage of a charge comes from the item use of the spear. The spear goal does not use the melee
hit.

## 12. Drowned

### 12.1 Goal lists

**LGOAL-DRW-001** (`source_suggested`, semantic, confidence: medium, fidelity: exact). The drowned has
this goal list:

| Priority | Goal | Flags | Parameters | Needs |
|----------|------|-------|------------|-------|
| 1 | break a door, only with the door break flag | none | | block change, clock |
| 1 | go to water (LGOAL-DRW-004) | move | `m = 1.0` | clock, fluid |
| 2 | trident attack (LGOAL-DRW-003) | move, look | `m = 1.0`, `I = 40`, `R = 10` | target, equipment, projectile |
| 2 | drowned melee (LGOAL-DRW-002) | move, look | `m = 1.0`, no follow | target, clock, fluid |
| 4 | trample a turtle egg (LGOAL-ZOM-009) | move, jump | `m = 1.0` | block change |
| 5 | go to a beach (LGOAL-DRW-005) | move, jump | `m = 1.0` | clock, fluid |
| 6 | swim up (LGOAL-DRW-006) | none | `m = 1.0` | clock, fluid |
| 7 | plain stroll (LGOAL-BEAR-003) | move | `m = 1.0` | light |
| 8 | look at a player | look | range 8 | |
| 8 | look around | move, look | | |

The drowned has no village crossing goal. Its plain stroll can end in water, because its `WATER` malus
is 0.

The target list is that of LGOAL-ZOM-002 with these changes:

| Priority | Goal | Parameters | Needs |
|----------|------|------------|-------|
| 1 | hurt-by | ignored type `drowned`, with the alert | target, mobs |
| 2 | nearest players | must see, filter: LGOAL-DRW-002 | target, clock, fluid |
| 3 | nearest `axolotl` | must see | target, mobs |

**LGOAL-DRW-002** (`source_suggested`, semantic, confidence: medium, fidelity: exact). An entity is a
**day target** when it is not bright outside, or the entity is in water. The drowned melee goal is the
zombie melee goal. Its start condition and its continue condition also need an attack target that is
a day target. The player filter of the target list is the same test. The other target goals do not
use it.

**LGOAL-DRW-003** (`source_suggested`, semantic, confidence: medium, fidelity: exact). The trident
attack goal is the ranged goal (CGOAL-RANGED-001 to 003). Its start condition also needs a `trident`
in the main hand. Its start action sets the aggressive bit and starts to use the item. Its stop action
ends the use and clears the bit. The ranged attack action throws a trident:

- the start point is the eye point, lowered by 0.1;
- the direction is `(tx - x, ty - y0 + 0.2 × q, tz - z)`. `(tx, tz)` is the position of the target,
  and `ty` is the height of its box at one third. `y0` is the `y` of the start point, and `q` is the
  horizontal length of `(tx - x, tz - z)`;
- the velocity follows PRJ-LCH-003, steps 2 to 5, with the speed 1.6 and the inaccuracy
  `14 - 4 × id`. The motion of the drowned is not added;
- the server plays `entity.drowned.shoot` with the volume 1.0 and the pitch `1 / (r × 0.4 + 0.8)`.

### 12.2 Water and land

**LGOAL-DRW-004** (`source_suggested`, semantic, confidence: medium, fidelity: distribution). The go
to water goal is an evaluation goal.

- Start condition: it is bright outside, the drowned is not in water, and one of 10 tries finds a
  `water` block. A try draws an offset from the block position: -10 to 9 on `x` and `z`, and -5 to 2
  on `y`.
- Start action: request a path to the bottom centre of that block with `m`.
- Continue condition: the path is not done.

**LGOAL-DRW-005** (`source_suggested`, semantic, confidence: medium, fidelity: distribution). The go
to beach goal has the cadence, the try counter, the continue condition and the goal tick of
LGOAL-ZOM-009, with these differences:

- Each search sets the cadence counter to `100 + ceil(r / 2)`, also a search that finds a target.
  The goal does not read `mob_griefing`.
- The target is a block with two air blocks above it, on whose top the drowned can stand. The
  vertical offsets are 0, 1, -1, 2, -2, and the radius is 0 to 7.
- After a search that finds a target, the start condition also needs these: it is not bright
  outside, the drowned is in water, and its `y` is the sea level minus 3 or more.
- The accepted distance is 1.0.
- The start action also sets the land search flag to false. There is no stop action.

**LGOAL-DRW-006** (`source_suggested`, semantic, confidence: medium, fidelity: distribution). The swim
up goal is an evaluation goal with no flags.

- Start condition: it is not bright outside, the drowned is in water, and its `y` is less than the
  sea level minus 2.
- Start action: set the land search flag to true.
- Goal tick: when the `y` of the drowned is less than the sea level minus 1, and the path is done or
  close, search `Dt(4, 8, p)`. `p` is the point at the `x` and `z` of the drowned, at the sea level
  minus 1. With a result, request a path to it with `m`. With none, the goal is stuck.
- Continue condition: the start condition is true, and the goal is not stuck.
- Stop action: set the land search flag to false.

A path is close when the feet point is less than 2 from the lowest corner of its target block. The
horizontal offset to `p` is zero. The direction of each try is thus uniform over the full circle
(LGOAL-DEV-004).

**LGOAL-DRW-007** (`source_suggested`, semantic, confidence: medium, fidelity: exact). A drowned
**wants to swim** when the land search flag is true, or its attack target is in water.

- When its eyes are under water and it wants to swim, its travel step differs. It adds the input with
  the strength 0.01, moves, and multiplies the velocity by 0.9. No gravity applies.
- The same two conditions set its swim state on the server. A drowned in the swim state takes no push
  from a fluid current.

**LGOAL-DRW-008** (`source_suggested`, semantic, confidence: medium, fidelity: exact). The move control
of a drowned replaces PATH-MOV-001 and PATH-MOV-002 while it wants to swim and is in water:

1. When the attack target is higher than the drowned, or the land search flag is true, add 0.002 to
   `v.y`.
2. When the operation is not `move_to` or the path is done, set the speed to 0. Stop.
3. Let `(dx, dy, dz)` be the wanted position minus the position, and `k` its length. Turn the yaw to
   the direction of `(dx, dz)`, at most 90 degrees. Set the body yaw to the yaw.
4. Let `g` be the speed modifier times `movement_speed`. Set the speed `w` to the old speed plus
   `0.125 × (g - old speed)`.
5. Add `(w × dx × 0.005, w × (dy / k) × 0.1, w × dz × 0.005)` to the velocity.

In each other state the drowned first subtracts 0.008 from `v.y` when it is not on the ground. The
shared move control then applies.

## 13. Zombified piglin

**LGOAL-PIG-001** (`source_suggested`, semantic, confidence: medium, fidelity: exact). The zombified
piglin has this goal list:

| Priority | Goal | Flags | Parameters | Needs |
|----------|------|-------|------------|-------|
| 1 | break a door, only with the door break flag | none | | block change, clock |
| 1 | spear (LGOAL-ZOM-010) | move, look | | target, equipment, item use |
| 2 | zombie melee | move, look | `m = 1.0`, no follow | target |
| 4 | trample a turtle egg | move, jump | `m = 1.0` | block change |
| 7 | stroll | move | `m = 1.0` | light |
| 8 | look at a player | look | range 8 | |
| 8 | look around | move, look | | |

It has no float goal and no panic goal.

**LGOAL-PIG-002** (`source_suggested`, semantic, confidence: medium, fidelity: exact). The target list
is this:

| Priority | Goal | Parameters | Needs |
|----------|------|------------|-------|
| 1 | hurt-by | no ignored type, with the alert (LGOAL-ZOM-003) | target, mobs |
| 2 | nearest players | must see, filter "angry at" | target, anger |
| 3 | reset of universal anger | with the alert | anger |

**LGOAL-PIG-003** (`source_suggested`, semantic, confidence: medium, fidelity: distribution). The
zombified piglin is a neutral mob. Its anger duration and its anger update are those of
LGOAL-BEAR-009. While it is angry and not a baby, `movement_speed` has a transient modifier
`attacking`, with the amount 0.05 and the operation `add_value`. The modifier goes away when the
anger ends.

**LGOAL-PIG-004** (`source_suggested`, semantic, confidence: medium, fidelity: distribution). When a
zombified piglin with no stored target gets one, it draws two delays:

- a sound delay, uniform from 0 to 20 ticks;
- an alert delay, uniform from 80 to 120 ticks.

When the sound delay is more than 0, it decreases by 1 in each AI step while the mob is angry. When it
reaches 0, the mob plays `entity.zombified_piglin.angry` with two times its sound volume and 1.8
times its voice pitch.

In each AI step with a stored target, the alert delay decreases by 1. When it is 0 instead, the mob
alerts if it sees the target, and draws a new alert delay. This alert gives the target to other
zombified piglins. Their boxes intersect the box of CGOAL-HURT-004 with `d` equal to the follow range.
Each must have no attack target, and must not be an ally of the target.

## 14. Skeleton and stray

### 14.1 Goal lists

**LGOAL-SKEL-001** (`source_suggested`, semantic, confidence: medium, fidelity: exact). The skeleton
and the stray have this goal list:

| Priority | Goal | Flags | Parameters | Needs |
|----------|------|-------|------------|-------|
| 2 | restrict sun (LGOAL-SKEL-006) | none | | clock, equipment, light |
| 3 | flee sun (LGOAL-SKEL-008) | move | `m = 1.0` | clock, equipment, fire, light |
| 3 | avoid `wolf`, 6 | move | | mobs |
| 4 | bow attack (LGOAL-SKEL-003), with a `bow` in a hand | move, look | `m = 1.0`, `R = 15` | target, equipment, item use, projectile |
| 4 | melee, with no `bow` in a hand | move, look | `m = 1.2`, no follow | target, equipment |
| 5 | stroll | move | `m = 1.0` | light |
| 6 | look at a player | look | range 8 | |
| 6 | look around | move, look | | |

The two types have no float goal and no panic goal. The list has one goal at the priority 4. The
server selects it again at each load and at each change of the equipment.

**LGOAL-SKEL-002** (`source_suggested`, semantic, confidence: medium, fidelity: exact). The target
list is this:

| Priority | Goal | Parameters | Needs |
|----------|------|------------|-------|
| 1 | hurt-by | no ignored type, no alert | target |
| 2 | nearest players | must see | target |
| 3 | nearest `iron_golem` | must see | target, mobs |
| 3 | nearest `turtle` | must see, filter: a baby turtle that is not in water | target, mobs, age |

### 14.2 Bow

**LGOAL-SKEL-003** (`source_suggested`, semantic, confidence: medium, fidelity: distribution). The bow
goal is a per-tick goal. The attack interval `I` is 20 ticks in `hard` and 40 ticks else. The goal
keeps a see count, an attack time, a strafe time and two strafe directions. At first the see count is
0, the attack time is -1 and the strafe time is -1.

- Start condition: the attack target exists, and a hand holds a `bow`.
- Continue condition: a hand holds a `bow`, and the target exists or the path is not done.
- Start action: set the aggressive bit.
- Stop action: clear the bit, set the see count to 0 and the attack time to -1, and end the item use.

Each goal tick with a target does these steps in this order:

1. Test the line of sight. When the result differs from "the see count is more than 0", set the count
   to 0. Then add 1 when the mob sees the target, else subtract 1.
2. When the squared feet distance is at most 225 and the count is 20 or more: clear the path and add
   1 to the strafe time. Else request a path to the target with `m`, and set the strafe time to -1.
3. When the strafe time is 20 or more: with a chance of 0.3, change the side direction. With a chance
   of 0.3, change the front direction. Set the strafe time to 0.
4. When the strafe time is 0 or more: set the front direction to "forward" when the squared distance
   is more than 168.75, and to "backward" when it is less than 56.25. Then strafe (LGOAL-SKEL-004)
   and turn the yaw and the pitch to the target, at most 30 degrees each. Else only set a look
   target at the target with 30 and 30.
5. When the mob uses the bow: when it does not see the target and the count is less than -60, end the
   use. When it sees the target and the use lasted 20 ticks or more, end the use, shoot
   (LGOAL-SKEL-005) and set the attack time to `I`.
6. When the mob does not use the bow: subtract 1 from the attack time. When it is then 0 or less, and
   the count is -60 or more, start to use the bow.

**LGOAL-SKEL-004** (`source_suggested`, semantic, confidence: medium, fidelity: exact). A strafe sets
the move operation to `strafe`, with the forward value 0.5 or -0.5 and the sideways value 0.5 or -0.5.
The sideways value is 0.5 for the clockwise direction. At the start, the directions are "forward" and
counterclockwise. The step `strafe` of the move control does these steps:

1. Set the mob speed to `f32(0.25 × movement_speed)`. The speed modifier of the goal has no effect.
2. Divide the two values by `max(1, their length)`, multiply them by that speed and rotate them by
   the yaw. Then examine the block at that offset from the position, at the block height of the mob.
   When its path type is not `WALKABLE`, use the forward value 1.0 and the sideways value 0.
3. Set the forward input and the sideways input to the two values. Set the operation to `wait`.

**LGOAL-SKEL-005** (`source_suggested`, semantic, confidence: medium, fidelity: distribution). A shot
of a skeleton kind makes an arrow:

- The arrow item is the arrow that a hand holds, else an `arrow`. The shot takes no item.
- The arrow starts at the point of PRJ-LCH-006.
- The direction is that of LGOAL-DRW-003 for a trident, with the arrow in place of the trident.
- The velocity follows PRJ-LCH-003, steps 2 to 5, with the speed 1.6 and the inaccuracy
  `14 - 4 × id`. The motion of the shooter is not added.
- The base damage is `2 × p + 0.11 × id + 0.57425 × (u1 - u2)`. `p` is the bow power of PRJ-LCH-001
  for the use time. `u1` and `u2` are random floats in `[0, 1)`.
- The arrow is not critical. PRJ-PCK-002, step 3, applies.
- The arrow of a stray also has the effect `slowness` with the amplifier 0. The duration is 600
  ticks times the potion duration scale of the arrow item.
- The server plays `entity.skeleton.shoot` with the volume 1.0 and the pitch `1 / (r × 0.4 + 0.8)`.

### 14.3 Sun

**LGOAL-SKEL-006** (`source_suggested`, semantic, confidence: medium, fidelity: exact). The restrict
sun goal is an evaluation goal.

- Start condition and continue condition: it is bright outside, and the head slot is empty.
- Start action: set the sun flag of the navigation.
- Stop action: clear the flag.

**LGOAL-SKEL-007** (`source_suggested`, semantic, confidence: medium, fidelity: exact). While the sun
flag is true, each new path is cut. This applies to each path request and each new search of the same
path. When the block at the position of the mob, raised by 0.5, is under open sky, the path does not
change. Else the path ends before its first node under open sky.

The cut comes after the cauldron rule of PATH-REQ-004, step 2.

Thus a skeleton in the shade does not walk into the sun, and a skeleton in the sun walks freely.

**LGOAL-SKEL-008** (`source_suggested`, semantic, confidence: medium, fidelity: distribution). The
flee sun goal is an evaluation goal.

- Start condition: all these conditions are true: there is no attack target; it is bright outside;
  the mob burns; its block position is under open sky; its head slot is empty; a hiding place
  exists.
- Hiding place: 10 tries draw an offset from the block position: -10 to 9 on `x` and `z`, and -3 to 2
  on `y`. The first try whose block is not under open sky wins (LGOAL-DEV-005).
- Start action: request a path to the bottom centre of that block with `m`.
- Continue condition: the path is not done.

## 15. Intentional deviations

**LGOAL-DEV-001**

- **Rule**: a wall climber with no path moves to the bottom centre of its goal block (LGOAL-SPD-006).
- **Reference**: it moves to the corner of the block with the smallest `x` and `z`.
- **Reason**: the corner comes from the integer block position. It has no purpose.
- **Visible to the client**: yes, the position of a climbing spider differs by up to 0.71 blocks.
- **Bug reference**: none.
- **Test**: a spider with a goal block east and a goal block west of it stops at the same distance
  from the two centres.

**LGOAL-DEV-002**

- **Rule**: the door position test measures to the centre of the door block (LGOAL-ZOM-007).
- **Reference**: it measures to the corner with the smallest `x` and `z`.
- **Reason**: the continue condition measures to the centre. The two tests can disagree, and the goal
  then starts and stops again.
- **Visible to the client**: yes, a zombie can start to break a door from a different distance.
- **Bug reference**: none.
- **Test**: a zombie on each of the four sides of a door starts the goal at the same distance.

**LGOAL-DEV-003**

- **Rule**: the village crossing goal restores `can_open_doors` to the door break flag
  (LGOAL-ZOM-008).
- **Reference**: after a path search it sets `can_open_doors` to true.
- **Reason**: a zombie that cannot break doors then plans paths through closed doors in each later
  search.
- **Visible to the client**: yes, such a zombie does not walk to a closed door after the goal ran.
- **Bug reference**: none.
- **Test**: after a village crossing, the path of a zombie without the flag does not cross a closed
  wooden door.

**LGOAL-DEV-004**

- **Rule**: a toward search whose horizontal offset to the point is zero uses a uniform direction
  over the full circle (LGOAL-DRW-006).
- **Reference**: each try of the swim up goal has a direction within 90 degrees of the positive `x`
  axis.
- **Reason**: the direction of a zero vector is an accident of the angle function.
- **Visible to the client**: yes, a drowned does not drift to the east while it swims up.
- **Bug reference**: none.
- **Test**: over many tries, the mean `x` offset of the candidates is 0.

**LGOAL-DEV-005**

- **Rule**: a hiding place needs only a block that is not under open sky (LGOAL-SKEL-008).
- **Reference**: the walk value of the block must also be less than 0. For a monster kind, the light
  value of the block must then be more than 0.5.
- **Reason**: the test rejects each dark hiding place. Its sign is opposite to the walk value of the
  monster.
- **Visible to the client**: yes, a burning skeleton also flees into dark places.
- **Bug reference**: none.
- **Test**: a burning skeleton next to a dark roofed cell starts the goal.

**LGOAL-DEV-006**

- **Rule**: the village defence goal starts only for a player that its query finds in the same
  evaluation (LGOAL-GOLEM-008).
- **Reference**: the goal keeps the last player that it found. It starts for that player again,
  without a new reputation test.
- **Reason**: a golem attacks a player whose reputation recovered, or who left the village.
- **Visible to the client**: yes, the golem does not attack that player again.
- **Bug reference**: none.
- **Test**: after the reputation of the player rises above -100, the goal does not start.

## 16. Unresolved

- **U1**: no specification states villages, points of interest, villager reputation or the villager
  wish for a golem. LGOAL-GOLEM-003, 005, 008 and LGOAL-ZOM-008 need them.
- **U2**: no specification states the flight and the hit of a thrown trident (LGOAL-DRW-003).
- **U3**: no specification states the damage of a spear charge (LGOAL-ZOM-010).
- **U4**: no specification states the state of an entity that rides another. The goals of this
  document are stated for a mob with no vehicle.
- **U5**: the sun cut of LGOAL-SKEL-007 and the lift of LGOAL-WATER-001 have no experiment. For the
  first, record a skeleton in a shed with an open side. For the second, record a zombie that walks
  against a bank in deep water.
