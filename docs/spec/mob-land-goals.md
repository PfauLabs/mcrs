# The goals of the land mobs

Version: see `assets/minecraft/version.json`.

| Field | Value |
|-------|-------|
| Entity types | `spider`, `cave_spider`, `creeper`, `iron_golem` |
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
- **Light value**: the number `L` of a block position (LGOAL-LIGHT-001).

### 0.2 Provenance, kind, confidence and fidelity

The labels of `mob-goals.md`, sections 0.2 and 0.3, apply.

### 0.3 ID prefix

| Prefix | Subject |
|--------|---------|
| `LGOAL-ALL` | rules for each type of this document |
| `LGOAL-LIGHT` | the light value, and its use |
| `LGOAL-PATH` | path flags |
| `LGOAL-SPD` | spider and cave spider |
| `LGOAL-CRP` | creeper |
| `LGOAL-GOLEM` | iron golem |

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

## 2. The light value

**LGOAL-LIGHT-001** (`source_suggested`, semantic, confidence: medium, fidelity: exact). The light
value `L` of a block position is `lerp(a, c, 1)`, in f32, with `a`, `c` and `l` as GOAL-POS-004
defines them.

**LGOAL-LIGHT-002** (`source_suggested`, semantic, confidence: medium, fidelity: exact). The walk
value of a candidate `p` for a monster kind is `0.5 - L(p)`. Thus a random position search of a
monster kind (GOAL-POS-002, GOAL-POS-003) selects the darkest of its candidates.

**LGOAL-LIGHT-004** (`design`, semantic, confidence: medium, fidelity: exact when `l` is 0 at each
position that a rule reads and the ambient light is 0, else envelope). A server without light on the
server side takes `L = 0` for each rule of this document that reads `L`. Thus all candidates of a
monster kind have the same walk value, and the first successful try wins.

## 3. Path flags

**LGOAL-PATH-002** (`source_suggested`, semantic, confidence: medium, fidelity: exact). The
navigation of the types of this document has these flags (PATH-NOD-010):

| Type | `can_float` | `can_open_doors` |
|------|-------------|------------------|
| `spider`, `cave_spider`, `creeper` | true | false |
| `iron_golem` | false | false |

The other flags have their defaults. Each type uses the default malus of each path type.

## 4. Spider and cave spider

**LGOAL-SPD-001** (`source_suggested`, semantic, confidence: medium, fidelity: exact). The spider and
the cave spider have this goal list:

| Priority | Goal | Flags | Parameters |
|----------|------|-------|------------|
| 1 | float | jump | |
| 5 | stroll | move | `m = 0.8` |
| 6 | look at a player | look | range 8 |
| 6 | look around | move, look | |

The two types have no panic goal. Thus a hit does not make them flee.

## 5. Creeper

**LGOAL-CRP-001** (`source_suggested`, semantic, confidence: medium, fidelity: exact). The goal list
of the creeper is this:

| Priority | Goal | Flags | Parameters |
|----------|------|-------|------------|
| 1 | float | jump | |
| 5 | stroll | move | `m = 0.8` |
| 6 | look at a player | look | range 8 |
| 6 | look around | move, look | |

The creeper has no panic goal.

## 6. Iron golem

The iron golem has no float goal and no panic goal. Thus it does not swim up in water, and a hit does
not make it flee.

**LGOAL-GOLEM-001** (`source_suggested`, semantic, confidence: medium, fidelity: exact). The goal
list of the iron golem is this:

| Priority | Goal | Flags | Parameters |
|----------|------|-------|------------|
| 7 | look at a player | look | range 6 |
| 8 | look around | move, look | |
