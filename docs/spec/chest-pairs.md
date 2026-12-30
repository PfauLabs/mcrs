# Chest pairs: behavioural specification

| Field | Value |
|-------|-------|
| Version | see `assets/minecraft/version.json` |

Two chests can join into one double chest. This document states which chests can join, how a placement
joins them, and how a shape update joins or splits them. It states only what a player, a client, a data
pack and a save file can see.

`block-placing.md` states the other parts of a placement: the target position, the look, the sneak and
`waterlogged`. `block-simulation.md`, section 4, states when a block gets a shape update. The slots of a
double chest are in `container-loot.md`, section 0.1, and its model is in `block-entity-models.md`,
BEM-SHAPE-001.

## 0. Conventions

### 0.1 Terms

- **Chest**: a block that CHP-KIND-001 selects.
- **Single chest**: a chest with `type=single`. **Half**: a chest with `type=left` or `type=right`.
- **Partner direction**, **partner position**: as CHP-PAIR-001 defines them.
- **Points at**: a half points at a position when that position is its partner position.
- **Other half**: as CHP-PAIR-002 defines it. **Double chest**: a half and its other half.
- **Can join**: as CHP-KIND-002 defines it.
- **Copper chest**, **stage**, **wax**: as CHP-KIND-003 defines them.
- **Target position**, **clicked position**, **face**, **look**, **sneak**, **placer**: as
  `block-placing.md`, section 0.1, defines them.
- **New chest**: the chest that a placement writes at the target position.
- **Shape update from a side**: as `block-simulation.md`, SIM-SHP-001, states it. The side is one of the
  six directions from the block to the neighbour that changed.

The clockwise direction of `north` is `east`, of `east` is `south`, of `south` is `west`, and of `west`
is `north`.

### 0.2 Provenance

- `source_suggested_black_box_confirmed`: taken from the reference implementation, and consistent with
  the record `tools/vanilla-server/experiments/chest-pairs/recording.json` of the vanilla server
  (section 6).
- `derived`: a consequence of other rules of this document.
- `design`: a choice of mcrs. The rule states the reason.

### 0.3 ID prefix

Rules of this document have the prefix `CHP-`. The topics are these:

- `KIND`: the blocks that the rules cover.
- `PAIR`: the two halves of a double chest.
- `PLC`: a placement.
- `UPD`: a shape update and a set.

## 1. The blocks

**CHP-KIND-001** (`design`, data, confidence high). A chest is a block whose property `type` has the
values `single`, `left` and `right`. The block definition gives the property. The name `type` alone is
not sufficient, because a slab has a property `type` with other values.

In the shipped data, the chests are `chest`, `trapped_chest` and the eight blocks of the tag
`#minecraft:copper_chests`. The `ender_chest` has no property `type`. Thus it is not a chest of this
document, and it never joins a block.

**CHP-KIND-002** (`source_suggested_black_box_confirmed`, semantic, confidence high). Two chests can join
when one of these conditions is true:

1. They are the same block.
2. Each of them is a copper chest. Their stage and their wax can be different.

Thus a `trapped_chest` cannot join a `chest`, and a `copper_chest` cannot join a `chest`. The properties
`type`, `facing` and `waterlogged` have no effect on this test.

**CHP-KIND-003** (`design`, data, confidence high). A copper chest is a chest of the tag
`#minecraft:copper_chests` whose block id has the form of this table. The tag comes from the loaded data
pack. The block id gives the stage and the wax:

| Path of the block id | Stage |
|----------------------|-------|
| `copper_chest` | 0 |
| `exposed_copper_chest` | 1 |
| `weathered_copper_chest` | 2 |
| `oxidized_copper_chest` | 3 |

A copper chest has wax when its path is `waxed_` and then a path of this table. The stage is then the
stage of that path. For example, `waxed_weathered_copper_chest` has the stage 2 and wax.

A data pack cannot change the stage or the wax of a block. A chest of the tag with another id is not a
copper chest, and it joins only the same block. Section 5 (DEV-1) states a difference of the reference.

## 2. The two halves of a double chest

**CHP-PAIR-001** (`source_suggested_black_box_confirmed`, semantic, confidence high). The partner
direction of a half comes from its `facing` and its `type`. For `left`, it is the clockwise direction of
`facing`. For `right`, it is the opposite of that direction. The partner position is the position of the
half plus one block in the partner direction.

| `facing` | Partner direction, `type=left` | Partner direction, `type=right` |
|----------|--------------------------------|---------------------------------|
| `north` | `east` | `west` |
| `east` | `south` | `north` |
| `south` | `west` | `east` |
| `west` | `north` | `south` |

**CHP-PAIR-002** (`source_suggested_black_box_confirmed`, semantic, confidence high). The block at the
partner position of a half is its other half when all these conditions are true:

- It is the same block. Two copper chests with a different stage or a different wax do not pass.
- Its `type` is the other value of `left` and `right`.
- Its `facing` is the same.

The property `waterlogged` has no effect. One half can hold water while the other half holds none.

A half with no other half acts as a single chest for each rule that reads the other half. The property
`type` of such a half does not change because of this rule. Only section 4 changes it.

These are the slots that a player sees after a use of the first block, which has
`facing=north,type=left`. A `strict` set wrote both blocks:

| First block | Block at the east of it | Slots |
|-------------|-------------------------|-------|
| `chest` | `chest[facing=north,type=right]` | 54 |
| `chest` | `chest[facing=north,type=right,waterlogged=true]` | 54 |
| `chest` | `chest[facing=south,type=right]` | 27 |
| `chest` | `chest[facing=north,type=left]` | 27 |
| `chest` | `chest[facing=north,type=single]` | 27 |
| `chest` | `trapped_chest[facing=north,type=right]` | 27 |
| `chest` | air | 27 |
| `copper_chest` | `copper_chest[facing=north,type=right]` | 54 |
| `copper_chest` | `exposed_copper_chest[facing=north,type=right]` | 27 |
| `copper_chest` | `waxed_copper_chest[facing=north,type=right]` | 27 |

## 3. A placement

**CHP-PLC-001** (`source_suggested_black_box_confirmed`, semantic, confidence high). This rule applies to
a placer who does not sneak. The `facing` of the new chest is the opposite of the look (PLC-STA-001).
The clicked block and the face have no effect.

The server reads the two neighbours of the target position across the axis of `facing`. A neighbour
passes when all these conditions are true:

- It can join the block of the held item.
- It is a single chest.
- It has the same `facing` as the new chest.
- CHP-PLC-003 permits the join.

The first of these tests that is true gives the `type` of the new chest:

1. The neighbour in the clockwise direction of `facing` passes: `type=left`.
2. The neighbour in the opposite direction passes: `type=right`.
3. In each other case: `type=single`.

The neighbour in the clockwise direction is on the left of the placer. These are the results for a
`chest` with the look south. Each new chest has `facing=north`:

| Neighbour at the east | Neighbour at the west | New chest | East after | West after |
|-----------------------|-----------------------|-----------|------------|------------|
| `chest[facing=north,type=single]` | air | `type=left` | `type=right` | air |
| air | `chest[facing=north,type=single]` | `type=right` | air | `type=left` |
| `chest[facing=north,type=single]` | `chest[facing=north,type=single]` | `type=left` | `type=right` | `type=single` |
| `chest[facing=south,type=single]` | air | `type=single` | `type=single` | air |
| `chest[facing=east,type=single]` | `chest[facing=north,type=single]` | `type=right` | `type=single` | `type=left` |
| `chest[facing=north,type=left]`, with its other half at the east of it | air | `type=single` | `type=left` | air |
| `chest[facing=north,type=right]`, with no other half | air | `type=single` | `type=right` | air |
| `trapped_chest[facing=north,type=single]` | air | `type=single` | `type=single` | air |
| `ender_chest[facing=north]` | air | `type=single` | no change | air |

A chest at the north, at the south, above or below the target position never joins. The other three
looks give the same results, turned with the look.

**CHP-PLC-002** (`source_suggested_black_box_confirmed`, semantic, confidence high). This rule applies to
a placer who sneaks. The tested position is the target position plus one block in the opposite direction
of the face:

- When the target position is the adjacent position, the tested position is the clicked position.
- When the clicked block is replaceable, the target position is the clicked position. The tested position
  is then the position behind the clicked block, seen from the face.

The new chest joins the chest at the tested position when all these conditions are true:

- The face is one of `north`, `south`, `west` and `east`.
- The chest at the tested position can join the block of the held item, and it is a single chest.
- The `facing` of that chest is not on the axis of the face.
- CHP-PLC-003 permits the join.

The new chest then has the `facing` of that chest, and the look has no effect. Its `type` is the value
that makes it point at the tested position (CHP-PAIR-001).

In each other case, the new chest has `type=single`, and its `facing` is the opposite of the look. It
does not join another neighbour, although CHP-PLC-001 can give a pair without the sneak.

These are the results for a `chest` with the look south. Each clicked chest is a `chest` with
`type=single`:

| Clicked chest | Face | New chest | Clicked chest after |
|---------------|------|-----------|---------------------|
| at the east of the target, `facing=north` | west | `facing=north,type=left` | `type=right` |
| at the east of the target, `facing=south` | west | `facing=south,type=right` | `type=left` |
| at the east of the target, `facing=east` | west | `facing=north,type=single` | `type=single` |
| at the east of the target, `facing=west` | west | `facing=north,type=single` | `type=single` |
| at the south of the target, `facing=east` | north | `facing=east,type=left` | `type=right` |
| at the south of the target, `facing=west` | north | `facing=west,type=right` | `type=left` |
| at the south of the target, `facing=north` | north | `facing=north,type=single` | `type=single` |
| at the south of the target, `facing=south` | north | `facing=north,type=single` | `type=single` |

These are other cases with sneak and the look south. Each new chest that does not join has
`facing=north,type=single`:

| Case | Result |
|------|--------|
| The face is up on stone or on a chest. A `chest[facing=north]` is at the east of the target. | no pair |
| The face is down on a chest. A `chest[facing=north]` is at the east of the target. | no pair |
| The face is west on stone. A `chest[facing=north]` is at the west of the target. | no pair |
| The face is west on a half. | no pair |
| The face is west on a `trapped_chest[facing=north]`. | no pair |
| The face is west on `short_grass`. A `chest[facing=south]` is at the east of the grass. | The new chest replaces the grass with `facing=south,type=right`. The old chest gets `type=left`. |
| The face is west on `short_grass`. A `chest[facing=north]` is at the west of the grass. | The new chest replaces the grass. There is no pair. |

**CHP-PLC-003** (`source_suggested_black_box_confirmed`, semantic, confidence high). When a copper chest
joins in a placement, both halves become one block. This is true with and without sneak. The stage and
the wax of this block come from the held item and from the old chest:

- The stage is the lower of the two stages.
- The block has wax only when both chests have wax.

The next three sentences are `design`. A placement does not join two chests when this block is not a copper
chest of the tag. The new chest then treats the old chest as a chest that it cannot join. The reason is
that a block outside the tag cannot be a half of this pair. Only a data pack that changes the tag gives
this case.

When the new chest does not join, its block is the block of the held item. The placement does not change
a neighbour that does not join. A shape update of the placement can make a neighbour half without a
partner a single chest (CHP-UPD-002).

| Held item | Old chest | Both halves |
|-----------|-----------|-------------|
| `copper_chest` | `oxidized_copper_chest` | `copper_chest` |
| `oxidized_copper_chest` | `exposed_copper_chest` | `exposed_copper_chest` |
| `waxed_copper_chest` | `exposed_copper_chest` | `copper_chest` |
| `oxidized_copper_chest` | `waxed_exposed_copper_chest` | `exposed_copper_chest` |
| `waxed_weathered_copper_chest` | `weathered_copper_chest` | `weathered_copper_chest` |
| `waxed_oxidized_copper_chest` | `waxed_exposed_copper_chest` | `waxed_exposed_copper_chest` |

The record holds all 64 combinations.

**CHP-PLC-004** (`source_suggested_black_box_confirmed`, semantic, confidence high). When the new chest
joins, the old chest becomes the other half of the new chest (CHP-PAIR-002). It gets the block of the new
chest and the other `type`. These values of the old chest stay as they are:

- its `facing` and its `waterlogged`;
- its items and the other data of its block entity.

The `waterlogged` of the new chest comes only from the target position (PLC-STA-005). The new chest is
a half that points at the old chest. Thus the old chest gets its state from the shape update of the
placement (CHP-UPD-001, CHP-UPD-003). The placement has no other rule for the old chest.

A chest is not a block with two parts. PLC-PRT-001, PLC-PRT-003 and PLC-PRT-007 do not apply to the old
chest. The placement uses one item and makes one `sound`, at the target position. PLC-PRT-006 states the
packets.

**CHP-PLC-005** (`design`, semantic, confidence high). A placement of a chest reads these neighbours for
PLC-LOD-001:

| Placer | Face | Neighbours that the placement reads |
|--------|------|-------------------------------------|
| does not sneak | each face | the two neighbours of CHP-PLC-001 |
| sneaks | `north`, `south`, `west` or `east` | the tested position of CHP-PLC-002 |
| sneaks | up or down | none |

The set does not depend on the result of a read. For example, a placer who does not sneak needs both
neighbours, also when the first neighbour gives the pair. The reason is the reason of PLC-LOD-001.

## 4. A shape update

In this section, P is the position of the chest that gets the shape update. The rules read the block at
P and the neighbour that changed. They read no other position.

**CHP-UPD-001** (`source_suggested_black_box_confirmed`, semantic, confidence high). A shape update from
a side makes the chest at P a half when all these conditions are true:

- The chest at P is a single chest.
- The neighbour at that side is a half, and it can join the chest at P.
- The neighbour has the same `facing`.
- The neighbour points at P.

The chest at P then gets the `type` that the neighbour does not have. Thus two single chests never join
through a shape update, also when they are next to each other and have the same `facing`.

**CHP-UPD-002** (`source_suggested_black_box_confirmed`, semantic, confidence high). A shape update from
the partner direction of a half makes the half a single chest when the new neighbour cannot join it.
Air, stone and a chest of another kind are examples. The half keeps its `facing`, its block, its items
and the other data of its block entity.

When the new neighbour can join the half, the half stays a half. This is also true when the neighbour is
not its other half: the neighbour can be a single chest or can have another `facing`. A shape update from
another side does not split a half, also when the half has no other half.

**CHP-UPD-003** (`source_suggested_black_box_confirmed`, semantic, confidence high). After CHP-UPD-001 and
CHP-UPD-002, a copper chest at P takes the block of the neighbour when both conditions are true:

- The chest at P is a half, and the shape update comes from its partner direction.
- The neighbour can join it.

The chest at P takes the stage and the wax of the neighbour, also when the stage of the neighbour is
higher. It keeps its `facing`, its `type`, its `waterlogged` and the data of its block entity.

Thus both halves of a copper double chest keep the same block. When honeycomb adds wax to one half, the
other half also gets wax. When an axe removes the wax or a stage from one half, the other half changes
too. A half that gets the next stage gives this stage to the other half (`derived`).

**CHP-UPD-004** (`source_suggested_black_box_confirmed`, semantic, confidence high). A shape update never
changes the `facing` or the `waterlogged` of a chest. A change of `waterlogged` in one half does not
change the other half and does not split the pair.

These are the results of one set at the neighbour position. The chest at P has `facing=north`, and the
neighbour position is at the east of P. When the chest at P is a half, its other half is at the east
before the set. When it is a single chest, air is at the east before the set:

| Chest at P | New neighbour at the east | Chest at P after | Rule |
|------------|---------------------------|------------------|------|
| `chest[type=left,waterlogged=true]` | air, stone or `ender_chest` | `chest[type=single,waterlogged=true]` | CHP-UPD-002 |
| `chest[type=left]` | `trapped_chest[facing=north,type=right]` | `chest[type=single]` | CHP-UPD-002 |
| `chest[type=left]` | `chest[facing=north,type=single]` | `chest[type=left]` | CHP-UPD-002 |
| `chest[type=left]` | `chest[facing=south,type=single]` | `chest[type=left]` | CHP-UPD-002 |
| `chest[type=left]` | `chest[facing=north,type=left]` | `chest[type=left]` | CHP-UPD-002 |
| `chest[type=left]` | `chest[facing=north,type=right,waterlogged=true]` | `chest[type=left]` | CHP-UPD-004 |
| `chest[type=single,waterlogged=true]` | `chest[facing=north,type=right]` | `chest[type=left,waterlogged=true]` | CHP-UPD-001 |
| `chest[type=single]` | `chest[facing=north,type=left]` | `chest[type=single]` | CHP-UPD-001 |
| `chest[type=single]` | `chest[facing=north,type=single]` | `chest[type=single]` | CHP-UPD-001 |
| `chest[type=single]` | `trapped_chest[facing=north,type=right]` | `chest[type=single]` | CHP-UPD-001 |
| `copper_chest[type=left]` | `exposed_copper_chest[facing=south,type=single]` | `exposed_copper_chest[type=left]` | CHP-UPD-003 |
| `copper_chest[type=left]` | `chest[facing=north,type=right]` | `copper_chest[type=single]` | CHP-UPD-002 |
| `copper_chest[type=single]` | `exposed_copper_chest[facing=north,type=single]` | `copper_chest[type=single]` | CHP-UPD-001 |

In the second and in the twelfth row, the shape update of the split reaches the new neighbour. Thus the
new neighbour also becomes a single chest.

These are the results of a change at another side of the chest at P, with `facing=north`:

| Chest at P | Change | Chest at P after |
|------------|--------|------------------|
| `chest[type=left]`, with its other half at the east | stone at the west, the north, the south and above, and dirt below | `chest[type=left]` |
| `chest[type=left]`, with its other half at the east | `chest[facing=north,type=left]` at the west | `chest[type=left]` |
| `chest[type=left]`, with air at the east | stone at the west | `chest[type=left]` |
| `copper_chest[type=left]`, with its other half at the east | `exposed_copper_chest[facing=north,type=single]` at the west | `copper_chest[type=left]` |

**CHP-UPD-005** (`source_suggested_black_box_confirmed`, semantic, confidence high). A set of a chest with
`setblock` and without `strict` calculates the state from the neighbours, as CON-RUN-001 of
`block-connections.md` states for its subjects:

1. The state starts with the listed properties and the default values of the other properties.
2. The server applies CHP-UPD-001 to CHP-UPD-003 to this state for the sides `west`, `east`, `north` and
   `south`, in this order.
3. Each listed property gets its listed value again. The block is not a property. Thus a copper chest can
   become another block, also when the command lists `type`.

The chest that the set writes then makes shape updates to its neighbours. A set with `strict` calculates
nothing and makes no shape update.

These are the results of a set at P. The neighbour at the east of P has `facing=north,type=right`, so it
points at P:

| Neighbour at the east | Set at P | Chest at P after | Neighbour after |
|-----------------------|----------|------------------|-----------------|
| `chest` | `chest[facing=north]` | `chest[type=left]` | `type=right` |
| `chest` | `chest[facing=north,type=single]` | `chest[type=single]` | `type=right` |
| `exposed_copper_chest` | `waxed_oxidized_copper_chest[facing=north]` | `exposed_copper_chest[type=left]` | `exposed_copper_chest[type=right]` |
| `copper_chest` | `oxidized_copper_chest[facing=north,type=left]` | `copper_chest[type=left]` | `copper_chest[type=right]` |

A half at the west and a half at the east can both point at P. The first side in the order of step 2 then
gives the `type`. With `facing=north`, the set `chest[facing=north]` gives `type=right`.

## 5. Intentional deviations

**DEV-1.**

- **Rule**: CHP-KIND-002, CHP-KIND-003.
- **Reference**: a copper chest tests only that the other chest is in the tag. A `chest` that a data pack
  adds to the tag passes this test, but the `chest` does not pass the copper chest. A copper chest that a
  data pack removes from the tag cannot join the same block.
- **Reason**: a pair needs two halves that agree. The test must give the same result from both sides.
- **Visible to the client**: only with a data pack that changes the tag `#minecraft:copper_chests`.
- **Bug reference**: none.
- **Test**: a differential test does not change this tag.

## 6. Experiments

| Experiment | Steps | Rules |
|------------|-------|-------|
| E1 | Run `tools/vanilla-server/experiments/chest-pairs/run.py`. It runs each case of `cases.json` in a frozen world, for each of the four looks. Then it places each of the eight copper chests next to each of the eight copper chests. It reads the state at each position of the case. For a case with `open`, it also reads the menu type that the server opens. The record of one run is in `recording.json` of the same directory. | CHP-KIND-002, CHP-PAIR-001, CHP-PAIR-002, CHP-PLC-001 to CHP-PLC-004, CHP-UPD-001 to CHP-UPD-005 |

## 7. Unresolved

None.
