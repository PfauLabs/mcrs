# The warden: type data and the state after `summon`

Version: see `assets/minecraft/version.json`.

| Field | Value |
|-------|-------|
| Entity type | `minecraft:warden` |
| Data | `assets/mcrs/reports/registries.json`, the type artefact, the attribute artefact |

This document states the type data of the warden, its default attributes, and its state after the
command `summon`.

## 0. Conventions

### 0.1 Terms

- The terms of `entity-tracking.md`, section 0.1, apply.
- **Warden**: an entity of the type `minecraft:warden`.
- **Type artefact**:
  `crates/render/model/mcrs_minecraft_block_model/tests/fixtures/vanilla/entity_types.json`.
- **Attribute artefact**:
  `crates/data/entity/mcrs_minecraft_entity/tests/fixtures/vanilla/attributes.json`, the part
  `default_attributes`.

### 0.2 Provenance, kind and confidence

The labels of `registry.md`, section 0.3, apply. The kinds of rule are those of `README.md`,
section "Semantics, not accidents".

### 0.3 ID prefix

| Prefix | Subject |
|--------|---------|
| `WARDEN-TYPE` | type data and attributes |
| `WARDEN-SUM` | the state after `summon` |
| `WARDEN-E` | experiments |

### 0.4 Scope

In scope: the type data, the default attributes, the box, and the result of `summon`.

Out of scope: the AI, the anger, the sounds, the drops, and the warden that a sculk shrieker makes.
`client-mob-warden.md` states what the client draws for a warden.

## 1. Type data

**WARDEN-TYPE-001** (`source_suggested_black_box_confirmed`, wire, confidence: high). The type data
of the warden (TRK-TYPE-001):

| Field | Value |
|-------|-------|
| Wire id | 148 |
| Category | walker, mob category `monster` |
| Width × height | `0.9F × 2.9F`, scalable |
| Eye height | `0.85F × 2.9F` in f32: `2.4650002F` |
| Baby form | none |
| Client tracking range | 16 |
| Update interval | 3 |
| Tracks velocity | yes |
| Fire immune | yes |
| Summonable | yes |
| Allowed in peaceful | no (TRK-SUM-002, step 3) |

The type artefact confirms the width, the height, the eye height, the range, the interval and the
fire immunity. The wire id comes from `assets/mcrs/reports/registries.json`. WARDEN-E2 confirms
the velocity, WARDEN-E3 the fire immunity and WARDEN-E4 the last row.

**WARDEN-TYPE-002** (`source_suggested_black_box_confirmed`, client agreement, confidence: high).
The default attributes of the warden are those of a living entity (ATR-BASE-002), with these
values:

| Attribute | Base value |
|-----------|-----------|
| `max_health` | 500 |
| `movement_speed` | `0.3F`, widened: `0.30000001192092896` |
| `knockback_resistance` | 1 |
| `attack_knockback` | 1.5 |
| `attack_damage` | 30 |
| `follow_range` | 24 |

Each other attribute has its attribute default. Thus the base `armor` is 0 and the base
`step_height` is 0.6. The attribute artefact confirms each value.

In the poses `emerging` and `digging`, the warden has the box of CENTS-RIDE-009
(`client-entities.md`). In each other pose of a live warden, the box has the dimensions of
WARDEN-TYPE-001.

## 2. The state after `summon`

**WARDEN-SUM-001** (`source_suggested_black_box_confirmed`, semantic, confidence: high). A warden
that `summon` makes, with or without the `<nbt>` argument, does not emerge:

- Its pose at the spawn is `standing`, thus its box has the full height.
- It can take damage from the first tick.
- The field "data" of its `add_entity` is 0 (TRK-SPN-002).
- Its health is 500. The health is the only entry of its spawn bundle that differs from the default
  (TRK-DATA-002), except the left hand of WARDEN-SUM-002.

A warden that a sculk shrieker makes starts in the pose `emerging`; that case is out of scope.
WARDEN-E1 confirms the state after `summon`.

**WARDEN-SUM-002** (`source_suggested_black_box_confirmed`, semantic, confidence: medium). `summon`
without the `<nbt>` argument applies the first spawn setup. For a warden, the setup sets the follow
range bonus and the left hand of TRK-SUM-008 (`entity-tracking.md`). It gives no equipment and no
baby. The setup also delays the first dig of the AI. The compound `{}` skips the setup
(TRK-SUM-003). WARDEN-E1 confirms the follow range bonus.

## 3. Experiments

- **WARDEN-E1**: use a vanilla server with a flat world, the difficulty `normal` and a probe client
  that decodes the entity packets.
  1. Run `summon minecraft:warden 8 -60 8`. The `add_entity` has the type 148 and the data 0. The
     `set_entity_data` has only the entry `(9, 3, 500.0)`.
  2. Test the box with entity selectors that have a volume. The top of the box is between 2.8 and 3
     blocks above the feet.
  3. Read the base of each attribute of WARDEN-TYPE-002 with `attribute`. Each value agrees.
  4. Read the entity with `data get`. `follow_range` has the modifier
     `minecraft:random_spawn_bonus`.
  5. Run `damage` with the amount 7. The health becomes 493.
  6. Kill the warden, and run the summon again with `{}`. The spawn packets are the same, and
     `follow_range` has no modifier.
- **WARDEN-E2**: summon a warden, a zombified piglin and a bat in the air. The server sends
  `set_entity_motion` periodically for the warden and the zombified piglin. It does not do so for
  the bat, which does not track velocity.
- **WARDEN-E3**: summon a warden and a pig in lava. The pig loses health. The warden keeps the
  health 500 and does not burn.
- **WARDEN-E4**: set the difficulty `peaceful` and summon a warden. The command fails with
  `commands.summon.failed.peaceful`.

## 4. Unresolved

None.
