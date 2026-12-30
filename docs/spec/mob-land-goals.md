# The goals of the land mobs

Version: see `assets/minecraft/version.json`.

| Field | Value |
|-------|-------|
| Entity types | `spider`, `cave_spider`, `creeper`, `polar_bear`, `mooshroom`, `iron_golem` |
| Data | the data pack of the server jar |

This document states which goals these mobs have, and what an observer sees of each goal. An
observer is a player, a farm, a vanilla client or a test.

`mob-goals.md` (prefix `GOAL`) states the goal framework, the controls and the shared passive goals.
`entity-ai-timing.md` (prefix `AIT`) states when each part of the AI runs. `pathfinding.md` (prefix
`PATH`) states the path search and the path follower. This document states only the differences of
these types.

Each goal table of this document lists the goals that mcrs runs.

## 0. Conventions

### 0.1 Terms

- The terms of `mob-goals.md`, section 0.1, apply.
- **Monster kind**: an entity of one of the types `spider`, `cave_spider` or `creeper`.
- **Plain stroll**: the stroll goal of LGOAL-BEAR-003.

### 0.2 Provenance, kind, confidence and fidelity

The labels of `mob-goals.md`, sections 0.2 and 0.3, apply.

### 0.3 ID prefix

| Prefix | Subject |
|--------|---------|
| `LGOAL-ALL` | rules for each type of this document |
| `LGOAL-PATH` | path flags and path costs |
| `LGOAL-SPD` | spider and cave spider |
| `LGOAL-CRP` | creeper |
| `LGOAL-BEAR` | polar bear |
| `LGOAL-MOOSH` | mooshroom |
| `LGOAL-GOLEM` | iron golem |
| `LGOAL-DEV` | deviations |

## 1. Rules for each type

**LGOAL-ALL-001** (`source_suggested`, semantic, confidence: medium, fidelity: exact). A goal list
of this document has the priorities and the order of its rows (GOAL-FRM-001, GOAL-FRM-002). Each
goal of these lists permits an interrupt. The types of this document use the default head turn
speed, pitch limit and head yaw limit. The idle time rules of GOAL-STR-004 apply to them.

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

**LGOAL-ALL-004** (`source_suggested`, semantic, confidence: medium, fidelity: exact). The walk value
of a candidate `p` for a monster kind is `0.5 - L(p)`, with `L(p) = lerp(a, c, 1)` in f32. `a`, `c`
and `l` are as GOAL-POS-004 defines them. Thus a position search (GOAL-POS-002, GOAL-POS-003) selects
the darkest of its candidates.

## 2. Path flags and path costs

**LGOAL-PATH-001** (`source_suggested`, semantic, confidence: medium, fidelity: exact). The
navigation of the types of this document has these flags (PATH-NOD-010):

| Type | `can_float` | `can_open_doors` |
|------|-------------|------------------|
| `spider`, `cave_spider`, `creeper`, `polar_bear`, `mooshroom` | true | false |
| `iron_golem` | false | false |

The other flags have their defaults.

**LGOAL-PATH-002** (`source_suggested`, semantic, confidence: medium, fidelity: exact). These are the
rows of the malus table (PATH-MAL-001, PATH-MAL-002) of the types of this document:

| Entity type | Path type | Malus |
|-------------|-----------|-------|
| `polar_bear`, `mooshroom` | `FIRE_IN_NEIGHBOR` | 16 |
| `polar_bear`, `mooshroom` | `FIRE` | -1 |

Each other combination uses the default malus of the path type. Thus the `WATER` malus of each type
is 8.

## 3. Spider and cave spider

**LGOAL-SPD-001** (`source_suggested`, semantic, confidence: medium, fidelity: exact). The spider and
the cave spider have this goal list:

| Priority | Goal | Flags | Parameters |
|----------|------|-------|------------|
| 1 | float | jump | |
| 5 | stroll | move | `m = 0.8` |
| 6 | look at a player | look | range 8 |
| 6 | look around | move, look | |

The two types have no panic goal. Thus a hit does not make them flee.

## 4. Creeper

**LGOAL-CRP-001** (`source_suggested`, semantic, confidence: medium, fidelity: exact). The goal list
of the creeper is this:

| Priority | Goal | Flags | Parameters |
|----------|------|-------|------------|
| 1 | float | jump | |
| 5 | stroll | move | `m = 0.8` |
| 6 | look at a player | look | range 8 |
| 6 | look around | move, look | |

The creeper has no panic goal.

## 5. Polar bear

**LGOAL-BEAR-001** (`source_suggested`, semantic, confidence: medium, fidelity: exact). The goal list
of the polar bear is this:

| Priority | Goal | Flags | Parameters |
|----------|------|-------|------------|
| 0 | float | jump | |
| 1 | panic (GOAL-PNC-002, LGOAL-BEAR-002) | move | `m = 2.0` |
| 5 | plain stroll (LGOAL-BEAR-003) | move | `m = 1.0` |
| 6 | look at a player | look | range 6 |
| 7 | look around | move, look | |

**LGOAL-BEAR-002** (`source_suggested`, semantic, confidence: medium, fidelity: exact). The damage
type test of the panic goal of an adult polar bear uses the tag `panic_environmental_causes`. Each
other part of GOAL-PNC-002 and GOAL-PNC-003 applies. Thus a hit of a player does not make an adult
flee. Fire, lava or a cactus makes it flee.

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

## 6. Mooshroom

**LGOAL-MOOSH-001** (`source_suggested`, semantic, confidence: medium, fidelity: exact). The goal
list of the mooshroom is the goal list of the cow (GOAL-ANI-002), with the same priorities and
parameters:

| Priority | Goal | Flags | Parameters |
|----------|------|-------|------------|
| 0 | float | jump | |
| 1 | panic | move | `m = 2.0` |
| 6 | stroll | move | `m = 1.0` |
| 7 | look at a player | look | range 6 |
| 8 | look around | move, look | |

The mooshroom has no target list.

**LGOAL-MOOSH-002** (`source_suggested`, semantic, confidence: medium, fidelity: exact). The walk
value of a mooshroom is that of GOAL-POS-004 with `mycelium` in place of `grass_block`. A
`grass_block` below a candidate gives no preference. A server without light on the server side uses
GOAL-POS-006 in the same manner: 10 when the block below the candidate is `mycelium`, else 0.5.

## 7. Iron golem

The iron golem has no float goal and no panic goal. Thus it does not swim up in water, and a hit does
not make it flee.

**LGOAL-GOLEM-001** (`source_suggested`, semantic, confidence: medium, fidelity: exact). The goal
list of the iron golem is this:

| Priority | Goal | Flags | Parameters |
|----------|------|-------|------------|
| 7 | look at a player | look | range 6 |
| 8 | look around | move, look | |

## 8. Deviations

### LGOAL-DEV-001: The candidates of a monster kind are equal

- **Rule:** LGOAL-ALL-004.
- **Reference:** the walk value of a candidate `p` is `0.5 - L(p)`, with `L(p) = lerp(a, c, 1)` in
  f32 and `a`, `c` and `l` as GOAL-POS-004 defines them. Thus a search selects the darkest of its
  candidates.
- **This server:** all candidates of a monster kind have the same walk value. The first successful
  try wins.
- **Reason:** the server has no light on the server side.
- **Visible to the client:** yes, where the light differs between the candidates. There a monster
  does not prefer the darker place.
- **Bug reference:** none.
- **Test:** a differential test accepts each candidate of a search of a monster kind.
