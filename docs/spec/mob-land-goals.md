# The goals of the land mobs

Version: see `assets/minecraft/version.json`.

| Field | Value |
|-------|-------|
| Entity types | `spider`, `cave_spider`, `creeper`, `polar_bear`, `iron_golem`, `mooshroom` |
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

- The terms of `mob-goals.md`, section 0.1, apply.
- **Monster kind**: an entity of the type `spider`, `cave_spider` or `creeper`.
- **Light value**: the number `L` of a block position (LGOAL-LIGHT-001).
- **Light value of a mob**: `L` of the block position of its eye point.
- **Plain stroll**: the stroll goal of LGOAL-BEAR-003.

### 0.2 Provenance, kind, confidence and fidelity

The labels of `mob-goals.md`, sections 0.2 and 0.3, apply.

### 0.3 ID prefix

| Prefix | Subject |
|--------|---------|
| `LGOAL-TYPE` | type data that the goals read |
| `LGOAL-ALL` | rules for each type of this document |
| `LGOAL-LIGHT` | the light value, and its use |
| `LGOAL-PATH` | path costs and path flags |
| `LGOAL-SPD` | spider and cave spider |
| `LGOAL-CRP` | creeper |
| `LGOAL-BEAR` | polar bear |
| `LGOAL-MOOSH` | mooshroom |
| `LGOAL-GOLEM` | iron golem |

### 0.4 Scope and the column "Needs"

In scope: the float, panic, stroll and look goals of the six types, their path costs and their path
flags. Out of scope: each other goal of these types, the target lists, the attacks and the work of a
tick that is not a goal.

A goal list has a column "Needs". Each goal reads these things: the blocks, the positions of the
players, the damage record and the path search. The column names each further system that a goal
reads:

| Name | System |
|------|--------|
| fluid | the fluid heights and the motion of an entity in a fluid (`entity-fluids.md`) |
| light | the block light and the sky light of the server (LGOAL-LIGHT-001) |
| age | the age of a mob (ANIM-AGE-001) |
| love | the love state and the breed of an animal (`mob-animals.md`) |
| held item | the items that a player holds |
| village | villagers, villages and points of interest |

## 1. Type data

**LGOAL-TYPE-001** (`black_box_confirmed`, semantic, confidence: high, fidelity: exact). The types
have these attribute bases and adult dimensions:

| Type | `max_health` | `movement_speed` | `follow_range` | `step_height` | Width × height | Eye height |
|------|--------------|------------------|----------------|---------------|----------------|------------|
| `spider` | 16 | `0.3F` | 16 | 0.6 | `1.4F × 0.9F` | `0.65F` |
| `cave_spider` | 12 | `0.3F` | 16 | 0.6 | `0.7F × 0.5F` | `0.45F` |
| `creeper` | 20 | 0.25 | 16 | 0.6 | `0.6F × 1.7F` | `1.445F` |
| `polar_bear` | 30 | 0.25 | 20 | 0.6 | `1.4F × 1.4F` | `1.19F` |
| `iron_golem` | 100 | 0.25 | 16 | 1.0 | `1.4F × 2.7F` | `2.295F` |
| `mooshroom` | 10 | `0.2F` | 16 | 0.6 | `0.9F × 1.4F` | `1.3F` |

The attribute bases come from the fixture
`crates/data/entity/mcrs_minecraft_entity/tests/fixtures/vanilla/attributes.json`. The dimensions
come from the fixture
`crates/render/model/mcrs_minecraft_block_model/tests/fixtures/vanilla/entity_types.json`.

**LGOAL-TYPE-002** (`source_suggested`, semantic, confidence: medium, fidelity: exact). A baby polar
bear has the dimensions `0.7F × 0.7F` and the eye height `0.34375F`. A baby mooshroom has the baby
dimensions of the cow (ANIM-TYPE-001). The attribute bases of a baby are those of an adult.

## 2. Rules for each type

**LGOAL-ALL-001** (`source_suggested`, semantic, confidence: medium, fidelity: exact). A goal list of
this document has the priorities and the order of its rows (GOAL-FRM-001, GOAL-FRM-002). Each goal of
these lists permits an interrupt. The six types use the default head turn speed, pitch limit and
head yaw limit. The idle time rules of GOAL-STR-004 apply to the six types.

**LGOAL-ALL-002** (`source_suggested`, semantic, confidence: medium, fidelity: exact). "Look at a
player with the range `R`" is the look goal of GOAL-LKP-001 and GOAL-LKP-002, with `R` in place of
each 6 of those rules. Thus the query takes a player within `max(R × v, 2)`, and the goal continues
while the squared feet distance is at most `R²`.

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

## 4. Path costs and path flags

**LGOAL-PATH-001** (`source_suggested`, semantic, confidence: medium, fidelity: exact). These are the
rows of the malus table (PATH-MAL-001, PATH-MAL-002) of the six types:

| Entity type | Path type | Malus |
|-------------|-----------|-------|
| `polar_bear`, `mooshroom` | `FIRE_IN_NEIGHBOR` | 16 |
| `polar_bear`, `mooshroom` | `FIRE` | -1 |

`spider`, `cave_spider`, `creeper` and `iron_golem` have no row. They use the default malus of each
path type. Thus their `WATER` malus is 8, and their `FIRE` malus is 16.

**LGOAL-PATH-002** (`source_suggested`, semantic, confidence: medium, fidelity: exact). The
navigation flags (PATH-NOD-010) of the six types are these:

| Type | `can_float` | Each other flag |
|------|-------------|-----------------|
| `spider`, `cave_spider`, `creeper`, `polar_bear`, `mooshroom` | true | default |
| `iron_golem` | false | default |

## 5. Spider and cave spider

**LGOAL-SPD-001** (`source_suggested`, semantic, confidence: medium, fidelity: exact). The spider and
the cave spider have the same goal list. It has these rows among others:

| Priority | Goal | Flags | Parameters | Needs |
|----------|------|-------|------------|-------|
| 1 | float (GOAL-FLT-001) | jump | | fluid |
| 5 | stroll (GOAL-STR-001) | move | `m = 0.8` | light (LGOAL-LIGHT-002) |
| 6 | look at a player (LGOAL-ALL-002) | look | range 8 | |
| 6 | look around (GOAL-LKR-001) | move, look | | |

The two types have no panic goal. Thus a hit does not make them flee.

## 6. Creeper

**LGOAL-CRP-001** (`source_suggested`, semantic, confidence: medium, fidelity: exact). The goal list
of the creeper has these rows among others:

| Priority | Goal | Flags | Parameters | Needs |
|----------|------|-------|------------|-------|
| 1 | float | jump | | fluid |
| 5 | stroll | move | `m = 0.8` | light |
| 6 | look at a player | look | range 8 | |
| 6 | look around | move, look | | |

The creeper has no panic goal.

**LGOAL-CRP-002** (`source_suggested`, semantic, confidence: medium, fidelity: exact). The fall limit
of a creeper replaces the limit of PATH-NOD-008:

- with no attack target, it is 3;
- with an attack target, it is `floor((h - 1) + 3)` in f32, where `h` is the health.

Thus a creeper with the health 20 that has an attack target accepts a fall of 22 blocks on its path.

## 7. Polar bear

**LGOAL-BEAR-001** (`source_suggested`, semantic, confidence: medium, fidelity: exact). The goal list
of the polar bear has these rows among others:

| Priority | Goal | Flags | Parameters | Needs |
|----------|------|-------|------------|-------|
| 0 | float | jump | | fluid |
| 1 | panic (GOAL-PNC-002, LGOAL-BEAR-002) | move | `m = 2.0` | age |
| 5 | plain stroll (LGOAL-BEAR-003) | move | `m = 1.0` | |
| 6 | look at a player | look | range 6 | |
| 7 | look around | move, look | | |

A baby polar bear has the jump threshold 0 of GOAL-FLT-001, because its eye height is less than 0.4.

**LGOAL-BEAR-002** (`source_suggested`, semantic, confidence: medium, fidelity: exact). The damage
type test of the panic goal depends on the age:

- a baby polar bear uses the tag `panic_causes`;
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

## 8. Mooshroom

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

**LGOAL-MOOSH-002** (`source_suggested`, semantic, confidence: medium, fidelity: exact). The walk
value of a candidate `p` for a mooshroom is:

- 10, when the block below `p` is `mycelium`;
- else `L(p) - 0.5`.

A `grass_block` below a candidate gives no preference. A server without light on the server side uses
0.5 in place of `L(p) - 0.5`, as GOAL-POS-006 does for an animal.

## 9. Iron golem

The iron golem has no float goal and no panic goal. Thus it does not swim up in water, and a hit does
not make it flee.

**LGOAL-GOLEM-001** (`source_suggested`, semantic, confidence: medium, fidelity: exact). The goal
list of the iron golem has these rows among others:

| Priority | Goal | Flags | Parameters | Needs |
|----------|------|-------|------------|-------|
| 4 | village stroll (LGOAL-GOLEM-003) | move | `m = 0.6` | village, for the destinations near villagers |
| 7 | look at a player | look | range 6 | |
| 8 | look around | move, look | | |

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

The destination comes from villagers and points of interest near the golem. When there are none, the
destination is the result of the land search `L(10, 7)` (GOAL-POS-003). Thus a golem far from a
village still strolls. The chance of its start is half that of an animal.

## 10. Unresolved

No item.
