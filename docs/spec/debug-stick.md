# Debug stick: behavioural specification

| Field | Value |
|-------|-------|
| Version | see `assets/minecraft/version.json` |

This document states what the item `minecraft:debug_stick` does to a block. Sections 1 to 6 state the
right click, which changes the value of one property of the block. Section 7 states the left click, which
selects the property. The two parts are independent: the right click works without section 7.

Scope: the behaviour of the server. This document does not state what the client predicts
(`client-block-breaking.md`, CBK-PRD-001, states it for the left click). It does not state the
advancement triggers of a use.

## 0. Conventions

### 0.1 Terms

- **Refresh**, **acknowledgement**, **sneak**, **clicked position**, **observer**, **operator**, **turn**:
  as `block-placing.md`, section 0.1, defines them.
- **Stick**: a stack of the item `minecraft:debug_stick`.
- **User**: the player whose client sends the request.
- **Right click**: one `use_item_on` packet whose hand holds a stick.
- **Left click**: one start action of a break (`block-breaking.md`) with a stick in the selected hotbar
  slot.
- **Clicked block**: the block state at the clicked position at the turn of the request.
- **Property**: a named field of a block state, for example `axis`.
- **Selection**: the value of the component `minecraft:debug_stick_state` of the stick. It maps a block to
  the name of one property of that block (`registry-fields.md`, REG-FLD-563).
- **Property order**, **value order**: the orders of DBG-PRP-001 and DBG-PRP-002.

### 0.2 Provenance

The label `source_suggested_black_box_confirmed` marks a rule that comes from the reference
implementation and that an experiment of section 9 confirms on a vanilla server.

### 0.3 ID prefixes

| Prefix | Subject |
|--------|---------|
| `DBG-USE` | the right click: who can use it, its order and its results |
| `DBG-PRP` | the orders, the property and the next value |
| `DBG-SET` | the write of the block |
| `DBG-MSG` | the message |
| `DBG-HND` | the hands and the stack |
| `DBG-SEL` | the left click |

## 1. The right to use the stick

**DBG-USE-001** (`source_suggested_black_box_confirmed`, semantic). A user has the right to use the stick
when both of these conditions are true:

- The user is in creative mode.
- The permission level of the user is 2 or more.

This is the condition of PLC-REF-002. Level 1 does not give the right. An operator in survival mode,
adventure mode or spectator mode does not have the right. A `minecraft:can_place_on` component does not
give the right. Experiment E1.

**DBG-USE-002** (`source_suggested_black_box_confirmed`, semantic). The right click of a user without the
right changes no block, no stack and no statistic. The user gets a refresh and one acknowledgement. The
user gets no message, also when the clicked block has no property. An observer gets nothing. Experiment
E1.

## 2. The place in the order of a request

**DBG-USE-003** (`source_suggested_black_box_confirmed`, semantic). The stick acts after steps 1 to 8 of
PLC-ORD-001, in the place of steps 9 to 15. A request that one of the steps 1 to 8 refuses or completes
does not reach the stick. This includes a stick with an active cooldown (step 8). The tests of
DBG-USE-001 come after step 8. Experiments E1, E2 and E3.

**DBG-USE-004** (`source_suggested_black_box_confirmed`, semantic). The use of the clicked block (step 7)
comes before the stick, also for a user with the right.

- Without sneak, a block that acts uses the request, and the stick does nothing. A lever changes its
  power, and a chest opens. The user gets no message of the stick.
- With sneak, the block does not act (PLC-INT-002), and the stick acts.

Thus the main hand can change a lever or a chest only with sneak, which selects the previous value
(DBG-PRP-004). Experiment E2.

**DBG-USE-005** (`source_suggested_black_box_confirmed`, semantic). For a user with the right, the stick
does these tests in this order. The first test that is true sets the result.

1. The clicked block has no property. The user gets the message `empty` (DBG-MSG-002), and no block
   changes. The right click is refused.
2. The stick does not have the component `minecraft:debug_stick_state`. The user gets no message, and no
   block changes. The right click is refused.
3. In all other cases, the server changes the block (section 4). The user gets the message `update`
   (DBG-MSG-003). The right click succeeds.

The item definition gives the component with an empty map to each stick. Only a stack that removes the
component, for example `minecraft:debug_stick[!minecraft:debug_stick_state]`, gets result 2. Experiment
E3.

**DBG-USE-006** (`source_suggested_black_box_confirmed`, semantic). Each right click runs at its turn
(PLC-ORD-002). It reads the block state that the earlier requests of the tick wrote. Three right clicks
in one tick on a log with the `axis` value `x` write `y`, `z` and `x`, and the user gets three
messages. Experiment E3.

## 3. The property and the next value

**DBG-PRP-001** (`source_suggested_black_box_confirmed`, semantic). The property order of a block is the
order of the property names, compared by code point, with the smallest name first. The keys of
`properties` in the block definition have this order. The report `blocks.json` of the data generator of the
game does not always have it. For example, the report lists `type`, `facing`, `waterlogged` for a chest, and
the first property of a chest is `facing`. Experiment E4.

**DBG-PRP-002** (`source_suggested_black_box_confirmed`, semantic). The value order of a property is the
order of its values in the block definition, in the list under the name of the property in `properties`.
It is not always the alphabetical order.
Examples:

| Property | Value order |
|----------|-------------|
| each boolean property | `true`, `false` |
| each integer property | from the lowest value to the highest value |
| `axis` of a log | `x`, `y`, `z` |
| `facing` of a chest | `north`, `south`, `west`, `east` |

Experiment E4.

**DBG-PRP-003** (`source_suggested_black_box_confirmed`, semantic). The right click uses the property that
the selection gives for the clicked block. When the selection has no entry for that block, the right
click uses the first property of the property order. An entry for another block has no effect. The right
click never writes the selection. Experiment E3.

**DBG-PRP-004** (`source_suggested_black_box_confirmed`, semantic). Without sneak, the new value is the
value after the current value in the value order. The value after the last value is the first value. With
sneak, the new value is the value before the current value. The value before the first value is the last
value. Experiment E3.

**DBG-PRP-005** (`source_suggested_black_box_confirmed`, semantic). The reader of the component refuses
the whole component when one entry has one of these errors:

- The block is not in the block registry.
- The block does not have a property with that name.

Thus a right click never finds an unknown property name in a selection. The `item` command gives a syntax
error for such a component. Experiment E3.

## 4. The write of the block

**DBG-SET-001** (`source_suggested_black_box_confirmed`, semantic). The server writes the clicked block
with the new value of the one property. Each other property keeps its value. The write is one set with
the flags *sync-clients* and *keep-shape* (value 18, `block-simulation.md`, SIM-SET-001 and SIM-SET-002).
There is no test of support, of entities in the way or of neighbours. There is no sound. Experiment E5.

**DBG-SET-002** (`source_suggested_black_box_confirmed`, semantic). The write itself makes no neighbour
updates, no comparator updates and no shape updates. Thus the changed block and its neighbours keep a
state that normal play does not give. The observed results are:

| Changed block | Result |
|---------------|--------|
| a fence with fences to the west and to the east, `east` to `true` | only `east` of the changed fence is `true`; the neighbour fences do not connect |
| the lower half of a door, `open` to `true` | the lower half is open, and the upper half stays closed |
| the lower half of a door, `half` to `upper` | the door has two upper halves, and no part breaks |
| a wall torch, `facing` to a side with no block | the torch stays and does not drop |
| a slab, `waterlogged` to `true` | the slab holds water, and the water does not flow |
| a lever next to an unlit redstone lamp, `powered` to `true` | the lamp stays unlit |
| a block that an observer block watches | the observer block gives no pulse |

Experiment E5.

**DBG-SET-003** (`source_suggested_black_box_confirmed`, semantic). A later update of the changed block
runs as usual. When a neighbour of the changed fence changes, the fence calculates the connection to that
neighbour again. The other connections keep their values. When a neighbour of the waterlogged slab
changes, the water flows. Experiment E5.

**DBG-SET-004** (`source_suggested_black_box_confirmed`, semantic). The placement side effect of the
changed block runs (SIM-SET-002, step 2.7), with the state before the write as the old state. The old
state has the same block type. Thus a placement side effect that needs a change of the block type does
nothing. Two observed results are:

- An anvil with air below it falls after its `facing` changes.
- A repeater whose `powered` changes to `true` lights a redstone lamp at its output.

Experiment E5.

**DBG-SET-005** (`source_suggested_black_box_confirmed`, semantic). The block entity at the clicked
position stays, with its data. A chest keeps its items when its `facing` changes. Experiment E5.

## 5. The packets and the message

**DBG-MSG-001** (`source_suggested_black_box_confirmed`, wire). Each message of the stick is one
`system_chat` packet to the user, with the overlay flag true. The content is a translation with the key
and the arguments of the rules below. It has no colour and no other style. Each argument is a
string, not a component with its own translation. No other player and no console gets the message. Experiment
E3.

**DBG-MSG-002** (`source_suggested_black_box_confirmed`, wire). The message `empty` has the key
`item.minecraft.debug_stick.empty`. Its one argument is the full id of the clicked block, for example
`minecraft:stone`. Experiment E3.

**DBG-MSG-003** (`source_suggested_black_box_confirmed`, wire). The message `update` has the key
`item.minecraft.debug_stick.update` and two arguments:

1. the name of the property, for example `axis`;
2. the new value, in the text form that the block definition and the block state commands use. Examples
   are `y`, `true` and `7`.

Experiments E3 and E4.

**DBG-MSG-004** (`source_suggested_black_box_confirmed`, wire). The user gets these packets in this
order:

1. the message, when DBG-USE-005 gives one;
2. the refresh. For a right click that succeeds, it carries the new state of the clicked position;
3. for a right click that succeeds, the new state of each changed block. PLC-PLA-001 states the kind of
   this repeated packet;
4. one acknowledgement.

An observer gets the new state of each changed block. For a refused right click, an observer gets
nothing. Experiments E1 and E3.

## 6. The hands, the swing and the stack

**DBG-HND-001** (`source_suggested_black_box_confirmed`, semantic). A stick acts from each hand, with the
same result. Only the stack in the hand of the request counts (PLC-INV-001). A stick in the other hand
does nothing. Its only effect is that the user holds an item for PLC-INT-002.

For the hand value 1, a lever does not act (PLC-INT-006). Thus a stick in the off hand changes the lever
without sneak. DBG-HND-005 states when the vanilla client sends the hand value 1. Experiment E2.

**DBG-HND-002** (`source_suggested_black_box_confirmed`, semantic). A right click that succeeds starts an
observer-only swing of the hand of the request (`arm-swing.md`, SWG-SRC-006, SWG-SRC-007 and
SWG-DST-001). The user does not get `swing_animation`. A refused right click starts no swing, also when
the user gets the message `empty`. Experiments E1, E2 and E3.

**DBG-HND-003** (`source_suggested_black_box_confirmed`, semantic). A right click does not change the
stack: its count and its components stay. The user gets no slot update. Experiment E3.

**DBG-HND-004** (`source_suggested_black_box_confirmed`, semantic). A right click that succeeds adds 1 to
the statistic `minecraft.used:minecraft.debug_stick` of the user. A refused right click does not.
Experiments E1 and E3.

**DBG-HND-005** (`source_suggested_black_box_confirmed`, client agreement). In creative mode and in
survival mode, a user with a stick in the main hand clicks a block that does not act. The vanilla client
sends one `use_item_on` with the hand value 0. It sends no `use_item` and no `use_item_on` with the hand
value 1 for that click. This does not depend on the result on the server: the client does the same when
the right click is refused. The observed results of one
click without sneak are:

| Main hand | Off hand | Game mode | Clicked block | Hand values of the requests | Result |
|-----------|----------|-----------|---------------|-----------------------------|--------|
| stick | stone | creative | oak log | 0 | one step of `axis`, and one message `update` |
| stick | stone | creative | stone | 0 | no change, and one message `empty` |
| stick | stick | creative | oak log | 0 | one step of `axis`, and one message `update` |
| stick | stone | survival | oak log | 0 | no change, and no message |
| empty | stick | creative | oak log | 0, and then 1 | one step of `axis`, and one message `update` |

Thus one click makes a maximum of one step, also with a stick in each hand, and the stone in the off hand
is not placed. The server must not use the off hand on its own when the right click of the main hand is
refused. The off hand acts only for a request with the hand value 1. For the last row, `block-placing.md`,
PLC-HND-003, states the sequences. Experiment E7.

## 7. The left click

**DBG-SEL-001** (`source_suggested_black_box_confirmed`, semantic). A left click never breaks the block,
in each game mode and at each permission level (BRK-REF-002). A left click of a user without the right
of DBG-USE-001 sends no message and does not change the stack. A stick in the off hand has no effect: an
empty main hand breaks the block. Experiment E6.

**DBG-SEL-002** (`source_suggested_black_box_confirmed`, semantic). For a user with the right, the left
click runs in step 5 of BRK-ORD-001, at the test of the held item. It does these tests in this order. The
first test that is true sets the result.

1. The clicked block has no property. The user gets the message `empty` (DBG-MSG-002).
2. The stick does not have the component `minecraft:debug_stick_state`. The user gets no message.
3. In all other cases, the server selects a property (DBG-SEL-003). The user gets the message `select`
   (DBG-SEL-004).

The left click never changes the block state. Experiment E6.

**DBG-SEL-003** (`source_suggested_black_box_confirmed`, semantic). The server writes the selected
property into the selection, as the entry of the clicked block. The entries of other blocks stay. The new
property depends on the entry that the selection has for that block:

| Entry of the clicked block | Without sneak | With sneak |
|----------------------------|---------------|------------|
| none | the first property | the last property |
| a property | the property after it; after the last property, the first property | the property before it; before the first property, the last property |

The order is the property order (DBG-PRP-001). Thus the first left click without sneak on a new block
selects the property that the right click already uses. Experiment E6.

**DBG-SEL-004** (`source_suggested_black_box_confirmed`, wire). The message `select` obeys DBG-MSG-001 and
has the key `item.minecraft.debug_stick.select`. Its two arguments are:

1. the name of the property that the server selects;
2. the current value of that property in the clicked block, as text.

Experiment E6.

**DBG-SEL-005** (`source_suggested_black_box_confirmed`, wire). The user gets these packets in this order:

1. the message, when DBG-SEL-002 gives one;
2. one `block_update` with the current state of the clicked position;
3. `container_set_slot` with the changed stick, when the selection changes;
4. one acknowledgement.

When the selection changes, an observer that tracks the user gets `set_equipment`. An observer gets no
block state. The server starts no swing for the left click itself, and the statistic of DBG-HND-004 does
not change. Experiment E6.

## 8. Intentional deviations and unresolved points

### 8.1 Intentional deviations

This document adds no deviation. The deviation SWG-DEV-001 of `arm-swing.md` applies to the number of
`swing_animation` packets of DBG-HND-002.

### 8.2 Known defects

The entries of this part are not deviations. The rule states the behaviour that mcrs must have
(`block-placing.md`, section 10.2). A differential test must not use these cases.

| Rule | Defect of mcrs | Removal |
|------|----------------|---------|
| DBG-USE-006 | The stick reads the clicked block at the handling, not at its turn. It reads the direct writes of the breaks and of the earlier stick requests of the tick. It does not read their cascades or the placements of the tick. When a cascade or a placement changes the clicked block before the turn, the stick writes nothing, but the user still gets the message and the swing of the click. | The stick reads and writes the block at its turn. |
| DBG-USE-003 | The stick has no cooldown test. | The server has item cooldowns. |
| DBG-USE-004 | The clicked block does not act before the stick. A right click on a lever without sneak changes a property. | The server has the use of the clicked block. |
| DBG-HND-004 | The statistic does not change. | The server has statistics. |
| DBG-SEL-001 to DBG-SEL-005 | The left click selects no property, and it breaks the block in creative mode. | The left click of the stick exists. |

### 8.3 Unresolved

None.

## 9. Experiments

Use a vanilla server of the game version of `assets/minecraft/version.json`, with `online-mode=false`,
`level-type=minecraft:flat`, `spawn-protection=0` and `network-compression-threshold=-1`. Connect one
scripted client as the user and one as the observer, both in creative mode. Make the user an operator of
level 4, except where a step states another level. Put the user at `(0.5, -60, 0.5)`. Set the test block
at `(2, -60, 2)` with `setblock ... strict`, so that no neighbour changes it. Give the stick with
`item replace`. Set and clear sneak with `player_input`. After each request, read the packets of the two
clients, the component of the stick with `data get entity`, and the score of the criterion
`minecraft.used:minecraft.debug_stick`.

| Experiment | Steps | Rules |
|------------|-------|-------|
| E1 | Right-click an oak log and a stone. Do this as a player that is not an operator, and as an operator of level 1 and of level 2 in creative mode. Do this as an operator of level 4 in survival, adventure and spectator mode. In adventure mode, repeat with `can_place_on={}`. | DBG-USE-001, DBG-USE-002, DBG-USE-003, DBG-MSG-004, DBG-HND-002, DBG-HND-004 |
| E2 | Right-click a lever without sneak and with sneak. Right-click a chest without sneak. Put the stick in the off hand and empty the main hand. Right-click a log with each hand value, and with the hand value 1 and sneak. Right-click a lever with the hand value 1, and with the hand value 0 and sneak. | DBG-USE-003, DBG-USE-004, DBG-HND-001, DBG-HND-002 |
| E3 | Right-click a stone. Right-click an oak log three times, then two times with sneak. Right-click an oak fence with no component and with the selection `{"minecraft:oak_fence":"west"}`. Right-click a log with that selection. Remove the component, and right-click a log and a stone. Send three right clicks in one burst. Give a stick with `use_cooldown={seconds:3}` and right-click two times. Run `item replace` with an unknown block, and with an unknown property of a known block. | DBG-USE-003, DBG-USE-005, DBG-USE-006, DBG-PRP-003, DBG-PRP-004, DBG-PRP-005, DBG-MSG-001 to DBG-MSG-004, DBG-HND-002 to DBG-HND-004 |
| E4 | For each block with a property, set the default state. Right-click it with sneak and with no selection. Compare the message with the first name of the property order and with the previous value of the value order. | DBG-PRP-001, DBG-PRP-002, DBG-MSG-003 |
| E5 | Set each block of the table of DBG-SET-002, select its property with the component, and right-click it. Read the neighbours with `execute if block`. Then set a block next to the fence and next to the slab. Right-click an anvil two blocks above the ground, a repeater with a redstone lamp at each end, and a chest with an item in it. | DBG-SET-001 to DBG-SET-005 |
| E6 | Left-click a stone, an oak fence and an oak log, with and without sneak, and with and without an entry in the selection. Continue until the selection wraps in each direction. Repeat with the component removed, with the stick in the off hand, at level 1 and with no level. In survival mode, left-click a torch, then dig oak leaves to the finish action. | DBG-SEL-001 to DBG-SEL-005 |
| E7 | Connect the vanilla client as an operator of level 4 through a proxy that records each packet. Set the pitch to 45. For each row of the table of DBG-HND-005, set the clicked block at `(0, -61, 2)`, give the two items, and press the use key for one client tick. Set the oak log with `axis=x`. Read the requests, the messages, the clicked block and the block above it. The input is `tools/vanilla-client/scenarios/debug-stick-hands.txt`. | DBG-HND-005 |
