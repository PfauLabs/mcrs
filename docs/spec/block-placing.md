# Block placing: behavioural specification

| Field | Value |
|-------|-------|
| Version | see `assets/minecraft/version.json` |

This document states how a player places a block in creative mode, and what the server sends for it. It
states only what a client, the server console and the server files show. Most rules come from a vanilla server in offline mode, with scripted clients. A rule with a
`source_suggested` label comes from the reference implementation. Section 12 gives
the experiments.

Scope: creative mode, and the refusals that other game modes cause. This document does not state the
inventory (`inventory.md`), a full table of block states or the use of an item that is
not a block item.

## 0. Conventions

### 0.1 Terms

- **Server**, **client**, **vanilla server**, **clientbound**, **serverbound**, **VarInt**, **offline
  mode**: as `login.md`, section 0.1, defines them.
- **Block cube**, **block corner**, **eye position**: as `block-breaking.md`, section 0.1, defines them.
- **Placer**: the player whose client sends the `use_item_on` packet.
- **Observer**: another player connected to the same dimension.
- **Clicked position**: the position field of the `use_item_on` packet.
- **Face**: the face field of the `use_item_on` packet.
- **Cursor**: the three float fields of the `use_item_on` packet. They are relative to the block corner
  of the clicked position.
- **Adjacent position**: the clicked position, moved one block in the direction of the face.
- **Target position**: the position that receives the new block (PLC-TGT-001).
- **Held item**: the item in the hand that the packet names (PLC-INV-001).
- **Block item**: an item that has a block to place.
- **Sneak**: the placer has sent `player_input` with the bit 32 set.
- **Sequence**: the last field of the `use_item_on` packet.
- **Click**: one use of a block by the player of a vanilla client, with the use key. A key that stays down
  gives more than one click (PLC-HND-005).
- **Main-hand request**: a `use_item_on` packet with the hand value 0.
- **Off-hand request**: a `use_item_on` packet with the hand value 1.
- **Acknowledgement**: one clientbound `block_changed_ack` packet.
- **Refresh**: one `block_update` for the clicked position and then one `block_update` for the adjacent
  position. Each packet carries the current state of its position.
- **Open teleport**: a teleport that the client has not accepted.
- **Placement**: the server changes the block at the target position.
- **Turn**: the place of a request in the request order. At its turn, the server runs each step of the
  request, and the request completes with its cascades (PLC-TCK-001).
- **Handling**: the point where the server reads a request. Only the known defects of section 10.2 use
  this term.
- **Request order**: the order in which the server receives the break requests and the placement
  requests of all players (PLC-TCK-001).
- **Refusal**: the server does not change a block.
- **Replaceable block**: a block that a placement can overwrite (PLC-TGT-002).
- **Operator**: a player in the operator list of the server. Its permission level is 4 by default.
- **Block predicate**: as `predicates.md`, section 5.1, defines it (REG-FLD-614).
- **Break request**: a request that breaks a block (`block-breaking.md`).
- **Cascade**: the shape updates and the neighbour updates that a block write causes, and the block
  writes that they cause in turn (`block-simulation.md`, SIM-SHP-001 and SIM-NBR-001).

### 0.2 Provenance

- `black_box_confirmed`: shown by an experiment on a vanilla server.
- `source_suggested_black_box_confirmed`: taken from the reference implementation, and consistent with an
  experiment on a vanilla server.
- `source_suggested`: taken from the reference implementation, with no experiment result. Section 12
  attaches an experiment.
- `design`: an mcrs choice where the reference states nothing, or where mcrs selects a different
  behaviour. The rule states the reason.
- `unresolved`: not decided. Section 11 collects these items, with an experiment for each item.

All the results come from one vanilla server on one machine. Experiment E63 uses the vanilla client, and the
other experiments use scripted clients. A rule that rests on
one observation states this.

### 0.3 ID prefix

Each rule has an ID with the prefix `PLC`.

## 1. The request

**PLC-REQ-001** (`black_box_confirmed`, wire). The `use_item_on` packet has these fields, in this order:
hand (VarInt), position (long), face (VarInt), cursor x, y and z (three floats), inside (boolean), world
border hit (boolean), sequence (VarInt).

**PLC-REQ-002** (`black_box_confirmed`, wire). The face values are 0 down, 1 up, 2 north, 3 south, 4 west
and 5 east.

**PLC-REQ-003** (`black_box_confirmed`, semantic). The values of inside and world border hit had no
effect in each tested case. The tested cases are stone on stone, with each pair of values.

**PLC-REQ-004** (`black_box_confirmed`, semantic). A packet that does not decode closes the connection.

The reference implementation also accepts hand and face values that the vanilla client does not send.
This document leaves their meaning unspecified.

**PLC-REQ-005** (`black_box_confirmed`, semantic). The server ignores a request until the client has
loaded. There is no acknowledgement, no block state and no placement. The client has loaded after it
sends `player_loaded`, or about 60 ticks after the player joins. This agrees with
BRK-REQ-005. The client of a dead player stays not loaded until the server accepts the respawn
request, also after `player_loaded` or 60 ticks (`player-death.md`, PLD-DTH-005).

**PLC-REQ-006** (`source_suggested`, semantic). The server ignores a request when the held item is not
enabled by the enabled features of the world. The placer gets one acknowledgement and nothing else.
Experiment E49.

### 1.1 The requests of one click

This section states what the vanilla client sends. Experiment E63 gives the results.

**PLC-HND-001** (`source_suggested_black_box_confirmed`, wire). A click on a block starts with one
main-hand request. The client sends it also when the main hand is empty. A click can then have these
packets, in this order:

1. one `use_item` packet with the hand value 0;
2. one off-hand request;
3. one `use_item` packet with the hand value 1.

PLC-HND-002 and PLC-HND-003 state when the client sends each of them.

**PLC-HND-002** (`source_suggested_black_box_confirmed`, wire). The click ends after the main-hand request,
with no other packet of the list, when the client predicts one of these results:

- the clicked block acts. The tested block is a chest, with an empty main hand and with a stick;
- the item in the main hand places a block;
- the item in the main hand acts on the clicked block. The tested item is `minecraft:debug_stick`, in
  creative mode and in survival mode. The click ends also when the server refuses the use
  (`debug-stick.md`, DBG-HND-005 and experiment E7 of that document);
- the placement of the item in the main hand is refused. The tested case is a target position in the box of
  the placer. An item that adventure mode refuses (PLC-INV-010) does not end the click;
- the placer is in spectator mode.

**PLC-HND-003** (`source_suggested_black_box_confirmed`, wire). When PLC-HND-002 does not end the click, the
item in the main hand decides the next packets:

| Main hand | Packets after the main-hand request | Sequence of the off-hand request |
|-----------|-------------------------------------|----------------------------------|
| empty | the off-hand request | the sequence of the main-hand request plus 1 |
| an item whose `use_item` has no effect: `minecraft:stick`, a bow with no arrow, dirt that adventure mode refuses | `use_item` with the hand value 0, and then the off-hand request | the sequence of the main-hand request plus 2 |
| an item whose `use_item` has an effect: a snowball | `use_item` with the hand value 0 | no off-hand request |

The table does not apply to `minecraft:debug_stick` in creative mode or in survival mode, because
PLC-HND-002 ends that click. The client then sends no `use_item` and no off-hand request.

The client sends the off-hand request also when the off hand is empty. After an off-hand request that has
no effect, the client sends `use_item` with the hand value 1 when the off hand holds an item. The tested case
is stone in adventure mode. With an empty off hand, the click ends after the off-hand request.

**PLC-HND-004** (`source_suggested_black_box_confirmed`, wire). All packets of one click come in one client
tick, before the `client_tick_end` of that tick. Each packet of PLC-HND-001 has the sequence of the packet
before it plus 1. No other packet with a sequence comes between them. A `player_action` that breaks a block
in the same client tick comes before the first packet of the click or after the last one. This
document does not state the position of packets without a sequence.

The two requests of one click have the same position, face, cursor, inside and world border hit.

**PLC-HND-005** (`source_suggested_black_box_confirmed`, wire). While the use key stays down, the client
starts a new click each 4 client ticks. Each click starts with a main-hand request, and its sequences
continue from the last sequence that the client used. The clicked position and the face can change from
one click to the next, because an earlier click placed a block.

**PLC-HND-006** (`source_suggested_black_box_confirmed`, client agreement). The vanilla client does not send
an off-hand request without a main-hand request of the same click before it. Thus an off-hand request belongs
to the click of the last main-hand request from the same player. The server must not require that the
sequence of the off-hand request is the sequence of the main-hand request plus 1. It is that sequence
plus 2 when the main hand holds an item.

## 2. A placement

**PLC-PLA-001** (`black_box_confirmed`, semantic). The placer gets, in this order:

1. a refresh;
2. the new state of each changed block;
3. one acknowledgement. The state of step 2 repeats a packet of step 1 when the changed block is at a position of
the refresh. Only the content of the packets is required. A parity test must not count this repeated
packet (kind: unspecified).

PLC-TCK-005 states when the server sends these packets.

**PLC-PLA-002** (`black_box_confirmed`, wire). The server sends `block_update` when one block changes in
a section. It sends `section_blocks_update` when more than one block in a section changes together.

**PLC-PLA-003** (`black_box_confirmed`, semantic). For one placement, an observer receives only the
packets applicable to it, in this order when present: `sound`, `swing_animation`, the new block
state. An observer does not get an acknowledgement or a refresh. For several placements in one tick,
the observer gets each delivered `sound` and `swing_animation` before the block states
([arm-swing.md](arm-swing.md), `SWG-DST-003`). An observer holding the chunk without tracking the
placer, or a repeat placement blocked by cooldown or the same-tick cap (`SWG-STA-005`, `SWG-STA-004`),
omits `swing_animation`.

**PLC-PLA-004** (`black_box_confirmed`, semantic). The placer does not get `sound` or `swing_animation`
for a placement.

**PLC-PLA-005** (`source_suggested_black_box_confirmed`, wire). The `sound` packet has the place sound
of the placed block, the category value 4, and the centre of the target position as its position. A block with two parts uses the target position, and not the other part. The sound set
of the placed state gives the sound. The block definition names the sound set
(`mcrs:block_sound_set`), and the `block_sound_set` registry of the data pack holds it. The volume is
`(v + 1) / 2` and the pitch is `p * 0.8`, where `v` and `p` are the volume and the pitch of the sound set.
Each has the default 1.0. A sound set with no place sound sends no `sound`.

**PLC-PLA-006** (`source_suggested_black_box_confirmed`, semantic). An observer gets the `sound` when
the distance from its position to the sound position is less than the range of the sound. The range is
16, or 16 times the volume when the volume is above 1. A sound event with a fixed range uses that range.
A distance of 15.9 gets it and 16.1 does not. An observer gets the new block state while
its client holds the chunk.

**PLC-PLA-007** (`black_box_confirmed`, wire). The `swing_animation` packet names the placer and the
hand (`0` main, `1` off). It sends the type and duration from `minecraft:interact_animation`
([arm-swing.md](arm-swing.md), `SWG-CMP-002`). Observers that do not track the placer receive no
packet ([arm-swing.md](arm-swing.md), `SWG-DST-001`). Single-packet emission when cooldown and tick
rules allow a swing follows DEV-3 (`design`, `deviation`; [arm-swing.md](arm-swing.md), `SWG-SRC-007`,
`SWG-STA-005`, `SWG-STA-004`).

**PLC-PLA-008** (`black_box_confirmed`, semantic). In creative mode, the held item does not change. The
placer gets no slot packet, and an observer gets no `set_equipment`.

**PLC-PLA-009** (`black_box_confirmed`, semantic). A block entity whose client data is not empty sends
`block_entity_data` after the block state and before the acknowledgement. The tested blocks are a sign, a
banner, a skull, a spawner, a structure block, a jigsaw block and a test block. A chest, a hopper and a
bed send no such packet. Each player whose client holds the chunk gets it.

**PLC-PLA-010** (`black_box_confirmed`, semantic). A sign and a hanging sign send `open_sign_editor` to
the placer. The placer gets one more `block_update` for the sign before this packet.

**PLC-PLA-011** (`black_box_confirmed`, semantic). The server handles a request between two ticks, as
BRK-BRK-007 states. The acknowledgement comes with the block states.

**PLC-PLA-012** (`black_box_confirmed`, semantic). A later result of the placement comes after the
acknowledgement. A fluid that flows and a block that falls are the tested cases. A change in the same
tick comes before it, in the same packet where the section is the same.
`block-simulation.md` states how neighbours update.

## 3. The target position

**PLC-TGT-001** (`black_box_confirmed`, semantic). The target position is the clicked position when the
block there is replaceable. Otherwise the target position is the adjacent position. The block at the
target position must also be replaceable, or the placement is refused.

The clicked position does not need support: a request on air places the block at that air position. A later rule can refuse the placement. The vanilla client does not send this request in
normal use.

**PLC-TGT-002** (`source_suggested_black_box_confirmed`, semantic). A block is replaceable when its
block definition has the `minecraft:replaceable` component, with these conditions. The
block tag `minecraft:replaceable` has the same members in this version, but the server does not read the
tag. A data pack that changes the tag does not change this set. Experiment E50.

- Snow is replaceable only with `layers=1` when the held item is not snow.
- With snow in hand, snow with fewer than 8 layers is replaceable at the adjacent position. At the
  clicked position, it is replaceable only with the face up. PLC-TGT-003 states the merge. This item is
- Water and lava are replaceable at each tested level: 0 and 4 for water, 0 and 2 for lava.
- Light is replaceable only as the adjacent position (PLC-INT-003).

These blocks are replaceable: air, cave air, short grass, fern, dead bush, bush, short dry grass,
water, lava, fire, vine, light, structure void, seagrass, crimson roots, tall grass, leaf
litter with one segment and bubble column. These blocks are not replaceable: snow with more
than one layer, dandelion, torch, oak sapling, barrier, kelp, nether portal, cobweb, bedrock and stone.

**PLC-TGT-003** (`black_box_confirmed`, semantic). When a block merges with the block in hand, the block
at the clicked position or the adjacent position counts as replaceable. A merge changes the block, and it
is a placement.

| Held item | Block | Face | Result |
|-----------|-------|------|--------|
| same slab | bottom slab | up | double slab |
| same slab | bottom slab | side, cursor y 0.7 | double slab |
| same slab | bottom slab | side, cursor y 0.3 | new bottom slab at the adjacent position |
| same slab | bottom slab | down | new top slab at the adjacent position |
| same slab | top slab | down | double slab |
| same slab | top slab | up | new bottom slab at the adjacent position |
| same slab | a slab at the adjacent position, either half | up | double slab |
| other slab | bottom slab | up | new slab at the adjacent position |
| same slab | double slab | up | new slab at the adjacent position |
| snow | snow, 1 or 7 layers | up | one more layer |
| snow | snow, 1 layer | side | new snow at the adjacent position |
| candle | candle, 1 | up | one more candle |
| candle | candle, 4 | up | refresh only |
| sea pickle | sea pickle | up | one more pickle |
| turtle egg | turtle egg | up | one more egg |

**PLC-TGT-004** (`black_box_confirmed`, semantic). A placement on one part of a tall plant removes the
other part. No item drops. The placer and each observer get `level_event` with type 2001 and the old
state of the other part, before the other packets.

**PLC-TGT-005** (`black_box_confirmed`, semantic). A placement on a fluid removes the fluid, unless the
placed state holds water (PLC-STA-005).

**PLC-TGT-006** (`source_suggested`, semantic). A block of PLC-TGT-002 is not replaceable when the held
item is the item of that block. A fern in hand on a fern places the fern at the adjacent position. The
blocks of PLC-TGT-003 and of PLC-TGT-007 have their own rule. Experiment E51.

**PLC-TGT-007** (`source_suggested_black_box_confirmed`, semantic). A glow lichen and a sculk vein are
replaceable when the held item is another item. A sculk vein has no `minecraft:replaceable` component,
but this rule applies to it too. With their own item in hand, they are replaceable only while a face can
still take a surface. Experiment E51.

## 4. Refusals

### 4.1 Refusals that send only an acknowledgement

**PLC-RCH-001** (`source_suggested_black_box_confirmed`, semantic). A request is refused when the
distance from the eye position to the nearest point of the block cube at the clicked position is the
limit or more. A distance less than the limit is in reach. The limit is the limit of BRK-RCH-001: the
value of the `minecraft:block_interaction_range` attribute of the placer, plus 1.0. With the base value
and no other modifier, the limit is 6.0 in creative mode and 5.5 in survival mode. The placer gets one
acknowledgement and no block state. An observer gets nothing. The face has no effect on the result, so a
target position further than the limit can receive a block.

The trace `tools/mcrs_minecraft_probe/traces/reach_placement.json` agrees with this rule. A placer
whose eye is 5.4 blocks from the block cube places a block in survival mode. At 5.5 and 5.6 blocks,
the request is refused. In creative mode, a request at 5.9 blocks places a block, and a request at 6.0
blocks is refused.

**PLC-CUR-001** (`black_box_confirmed`, semantic). A request is refused when a cursor value is below -0.5
or above 1.5. A value that is not a number also refuses it. The placer gets one acknowledgement and no
block state. An observer gets nothing. The limits hold to 0.00001: -0.5 and 1.5 pass, and
-0.50001 and 1.50001 do not.

**PLC-CUR-002** (`source_suggested`, semantic). In the refusal of PLC-CUR-001, the server console gets
one warning line. The line names the player, the cursor location and the clicked position. Experiment
E52.

### 4.2 The height limits

**PLC-HGT-001** (`source_suggested_black_box_confirmed`, wire). A clicked position above the height
limit of the dimension is refused. The placer gets `system_chat` in the overlay position, and then one
acknowledgement. The message is the translation key `build.tooHigh` in red, with the highest block `y` of
the dimension as the argument. A clicked position below the height limit does the same with the key
`build.tooLow` and the lowest block `y`. In the overworld, the arguments are 319 and -64.

**PLC-HGT-002** (`source_suggested_black_box_confirmed`, wire). A clicked position in the world with an
adjacent position outside the height limits is refused when the block at the clicked position is not
replaceable. The placer gets a refresh and one acknowledgement. The state of the adjacent position in the
refresh is `void_air`.

**PLC-HGT-004** (`source_suggested`, wire). The placer also gets the message of
PLC-HGT-001 before the refresh when all these conditions are true. Experiment E53.

- The face is up and the clicked `y` is at the upper height limit or above it.
- Or the face is down and the clicked `y` is at the lower height limit or below it.
- The request places no block and the clicked block does not act.
- The held item is a block item, a bucket that holds a fluid, flint and steel or a fire charge, and the
  item has no cooldown.

The reason of the refusal has no effect. A side face sends no message. Section 10 (DEV-2) states a
difference of the reference.

**PLC-HGT-003** (`black_box_confirmed`, semantic). A block with two parts that would pass the height
limit is refused with a refresh and one acknowledgement, and with no message. This rule
rests on one observation: a door with its lower part at `y=319`.

### 4.3 Spawn protection

**PLC-SPN-001** (`black_box_confirmed`, semantic). The conditions of BRK-SPN-001 refuse a request, with
the clicked position as the block position. The target position has no effect.

**PLC-SPN-002** (`black_box_confirmed`, wire). In this refusal, the placer gets `system_chat` in the
overlay position, a refresh, and one acknowledgement. The message is the translation key
`build.spawn_protection` in red, with the argument `x, y, z` of the clicked position. An observer gets
nothing.

**PLC-SPN-003** (`black_box_confirmed`, semantic). This refusal also stops the use of the clicked block
(section 5). A lever stays as it is and a chest does not open.

### 4.4 The world border and an open teleport

**PLC-BRD-001** (`black_box_confirmed`, semantic). A request is refused when the block corner of the
clicked position is outside the world border. The block corner is outside when `x` or `z` is below the
lower limit of the border, or is at or above the upper limit. The placer gets a refresh and one
acknowledgement. An observer gets nothing. An operator is also subject to this rule.
Section 10 (DEV-1) states a difference of the reference.

**PLC-BRD-002** (`black_box_confirmed`, semantic). The target position can be outside the border when the
clicked position is inside it. The block is placed.

**PLC-BRD-003** (`black_box_confirmed`, semantic). A bed with its head outside the border is refused with
a refresh and one acknowledgement. This rule rests on one observation.

**PLC-TEL-001** (`black_box_confirmed`, semantic). A request is refused while an open teleport exists
(`teleport-confirmation.md`). The placer gets a refresh and one acknowledgement. An observer gets
nothing. Section 10 (DEV-1) states a difference of the reference.

### 4.5 Refusals that send a refresh

**PLC-REF-001** (`black_box_confirmed`, semantic). In each case of this table, the placer gets a refresh
and then one acknowledgement. An observer gets nothing.

| Case |
|------|
| The hand is empty, or the held item is not a block item and does not act on the clicked block (section 6) |
| The target position does not hold a replaceable block (PLC-TGT-001) |
| The player is in spectator mode |
| The player is in adventure mode, and the `minecraft:can_place_on` component is absent (PLC-INV-010) or does not pass (PLC-INV-003) |
| The block needs support, and the position does not give it (PLC-SUP-001) |
| The placed block would overlap an entity (PLC-ENT-001) |
| The block is one of PLC-REF-002, and the player is not in creative mode with permission level 2 or more |
| The other part of the block cannot go in its position (section 8) |

**PLC-REF-002** (`source_suggested_black_box_confirmed`, semantic). A command block, a chain command
block, a repeating command block, a structure block, a jigsaw block, a test block and a test instance
block need a player in creative mode with the permission level 2 or more. Any other player cannot place
them. A barrier, a light, a structure void, a spawner and bedrock have no such limit.
Experiment E44.

**PLC-SUP-001** (`black_box_confirmed`, semantic). Some blocks need support from a neighbour. The rule of each block is block data, and section 11 (U2) states what remains
unknown. `block-support.md` states the support test of some blocks (SUP-RUN-002).

The support test reads the placed state at the target position, not the block that the placement
replaces. A later shape update reads the same predicate with the placed block at the target position
(`block-support.md`, SUP-RUN-002). Thus a block that passes the test does not break at the next shape
update. The reference reads the old block at the target position. No vanilla block that a player can
place has a support test that reads its own position, so the two readings give the same result.

**PLC-ENT-001** (`source_suggested`, semantic). A placement is refused when the collision shape of the
placed state overlaps the bounding box of a blocker. Contact alone is not an overlap. A spectator is never
a blocker. These entities are blockers:

- each living entity, for example a player, a pig, a villager, a zombie, a shulker and an armor stand
  that is not a marker;
- primed TNT, an end crystal and a falling block;
- each minecart and each boat.

The other entities are not blockers. Examples are an armor stand that is a marker, an item, an arrow, an
experience orb, a snowball, an item frame, an interaction, a marker, a block display, a leash knot and an
area effect cloud. Section 11 (U13) states the conflict for the armor stand, the minecarts, the boats,
the end crystal and the falling block. Experiment E57.

**PLC-ENT-002** (`black_box_confirmed`, semantic). The placer is also a blocker. The box
of a player that stands is 0.6 wide and 1.8 high, with the position at the centre of its bottom.

**PLC-ENT-003** (`black_box_confirmed`, semantic). A block with no collision shape has no such refusal. A
torch, a sapling, a rail and a tall plant do not hit a blocker. A bottom slab
under a blocker is placed when the box does not reach into the slab. A top slab with the same blocker is
refused.

**PLC-ENT-004** (`black_box_confirmed`, semantic). Only the part at the target position counts. A pig in
the upper part of a door or in the head of a bed does not refuse the placement.

**PLC-ENT-005** (`black_box_confirmed`, semantic). A mob with no health stays a blocker until the server
removes it. This rule rests on one observation.

### 4.6 The order of the checks

**PLC-ORD-001** (`source_suggested_black_box_confirmed`, semantic). The server applies the checks in this
order. The first check that refuses the request sets the result.

1. The enabled features of the held item (PLC-REQ-006).
2. Reach (PLC-RCH-001).
3. The cursor (PLC-CUR-001).
4. The height limits of the clicked position (PLC-HGT-001).
5. Spawn protection (PLC-SPN-001).
6. The open teleport (PLC-TEL-001) and the world border (PLC-BRD-001).
7. The use of the clicked block (section 5). A clicked block that the enabled features do not enable
   refuses the request here.
8. The held item: an empty hand, or an item with a cooldown, refuses the request. Then, in
   adventure mode, the tests of PLC-INV-003 and PLC-INV-010 apply.
9. An item that is not a block item, or a block that the enabled features do not enable.
10. The target position (PLC-TGT-001).
11. The operator blocks (PLC-REF-002).
12. The state for the placement, which includes the other part (section 8) and the face (section 7).
13. Support (PLC-SUP-001).
14. Entities in the way (PLC-ENT-001).
15. The height limits of the target position (PLC-HGT-002).

PLC-HGT-004 is not a check. Its message comes after all the steps. Steps 2 and 3 send the same packets, so a client cannot see
their order. The same is true of the two checks in step 6, except for the message of DEV-1, and of steps
8 to 15. Experiment E45. PLC-ORD-002 states when each step runs.

**PLC-ORD-002** (`source_suggested_black_box_confirmed`, semantic, confidence high). Each step of
PLC-ORD-001 runs at the turn of the request (PLC-TCK-001), in the order of PLC-ORD-001. Each step that
reads a block reads the world after each earlier request of the tick and its cascades. This is also true
of these steps:

- step 7, the use of the clicked block;
- the test of PLC-INV-003 in step 8;
- step 10, which selects the target position, and each step after it.

Thus the test of PLC-INV-003 refuses a request before step 9 and step 11. Its refusal does not start the
use of a held item with the `minecraft:consumable` component, and a refusal of step 9 or step 11 starts
it (PLC-INV-009).

Section 10.2 states the known defects of mcrs against this rule: the clicked block of step 7 (DEV-9),
the order of the steps (DEV-10) and the clicked block of the test of PLC-INV-003 (DEV-13).

### 4.7 Positions that are not loaded

**PLC-LOD-001** (`design`, deviation, confidence high). A placement reads these positions:

- the clicked position and the target position;
- each neighbour that the state of the placed block reads, for example the sides of a fence
  (`block-connections.md`, CON-RUN-006);
- each neighbour that the support test of the placed block reads (PLC-SUP-001).

When one of these positions is in a section that is not *loaded* (`block-simulation.md`,
SIM-SET-003), the server refuses the request. The block does not change. The placer gets one
acknowledgement. The placer also gets a `block_update` for each position of the refresh that is
loaded. The server tests each position when a step reads it, at the turn of the request
(PLC-ORD-002).

The set of positions does not depend on the result of a read. For example, a gate reads both sides
across its axis, also when the first side holds a wall. A position outside the vertical extent of the
dimension is not in this case: it reads as `minecraft:void_air`.

The server never reads a position that is not loaded as air. Such a read can give a state that
disagrees with the real neighbour. No shape update corrects that state when the section loads later.
Section 10 (DEV-5) states the difference of the reference.

### 4.8 Several requests in one tick

**PLC-TCK-001** (`source_suggested_black_box_confirmed`, semantic, confidence high). The request order
is the order of arrival at the server. This is true across players, and across break requests and
placement requests. A break request does not go before a placement request that arrived earlier. The
requests of one player keep the order of the packets on its connection.

The server processes each request whole at its turn, and the turns come in the request order. A break
request has a turn in the same order (`block-breaking.md`, BRK-TCK-001). At the turn of a placement
request, each step of PLC-ORD-001 runs (PLC-ORD-002). When no step refuses the request, the placement
occurs. The placement then completes with its cascades before the next turn starts. The turns of a tick
come before the scheduled block ticks of that tick (`block-simulation.md`, SIM-TICK-001, SIM-TICK-002).

At the turn, each step reads the world after each earlier request of the tick and its cascades. Each
step reads the placer and its held item after each earlier packet of the placer (PLC-INV-002) and each
earlier request of the tick (PLC-TCK-007). A refusal ends the request, and no block changes.

For example, two players click the top face of one `oak_slab[type=bottom]` at P with `oak_slab`, in
one tick. The first turn makes `oak_slab[type=double]` at P. At the second turn, the double slab at P
is not replaceable (PLC-TGT-003). Thus the target position is P + up, and `oak_slab[type=bottom]` goes
there. Experiment E61.

In a second example, dirt is at P and `short_grass` is at P + up. One player breaks the dirt and then
places stone on the top face of the short grass, in one tick. The cascade of the break removes the short
grass. At the turn of the placement, P + up holds air, so the stone goes to P + up.

Observed (`block-connections.md`, E13). `snow[layers=8]` stands on stone. One player breaks the stone
and then places a torch on the top face of the snow, with no tick between the requests. The cascade of
the break removes the snow. The reference refuses the torch. The positions of the stone, of the snow
and above the snow hold air, and no item drops. At the turn, the clicked position holds air, so it is
the target position, and the torch has no support below it. In the same experiment, one player places
a torch on the top face of stone and then breaks the stone. The torch breaks and drops one item.

Section 10.2 states the known defects of mcrs against this rule: the break requests have no turn in the
request order (DEV-12), and some steps of a placement run before the turn (DEV-9, DEV-10, DEV-11 and
DEV-13).

**PLC-TCK-002** (`black_box_confirmed`, semantic, confidence high). After the tick, a placed block of
`block-connections.md` has the connections that its rules give from the neighbours after the tick. This
is also true when a cascade of an earlier request changes a neighbour. Each neighbour of the placed
block also has the connections that its rules give after the tick.

Observed (`block-connections.md`, E13). Stone is at P + E. The game is frozen, so game time does not
advance, and no block tick, fluid tick or random tick runs between the requests (SIM-TICK-002,
SIM-TICK-004). The experiment does not record the server tick of each request. The result does not
need one server tick, because the reference completes each request with its cascades before the next
request (PLC-TCK-001). The subject is `oak_fence` at P:

- One player breaks the stone and then places the fence. The fence gets `east=false`. An `oak_fence`
  at P + W gets `east=true`.
- The player places the fence and then breaks the stone. The states are the same.
- One player breaks the stone, and another player places the fence. In the reverse order, the states
  are the same.
- A torch stands on the stone, and the fence is placed next to the torch. The torch breaks and drops one
  item. The fence gets `east=false`.
- `snow[layers=8]` stands on the stone, and the fence is placed next to the snow. The snow breaks, and
  the fence gets `east=false`. With the snow in place, its face gives a connection (CON-FENCE-001).

The rule rests on the fence. For the other subjects of `block-connections.md`, it is `derived` from
CON-RUN-002 and CON-RUN-003.

**PLC-TCK-004** (`source_suggested`, client agreement, confidence medium). Step 14 tests the box of the
placer after each movement of the placer that arrives before the request. A movement that arrives after
the request does not move this box. The vanilla client sends `use_item_on` before the movement of the
same client tick, and it predicts the placement with the position before that movement. A different box
can make the client show a block that the server refuses, or the reverse. For each other blocker, the
test reads its box at the turn. That box is the box at the end of the previous tick or the box after the
movements of this tick. This choice is unspecified. Experiment E60.

**PLC-TCK-005** (`design`, semantic, confidence high). The server sends the response to a placement
request in the tick in which it handles the request, after the turn of the request. The placer gets the
packets of PLC-PLA-001 in their order: a refresh, the new state of each changed block, and one
acknowledgement. A refusal gives the packets of the rule of section 4 that refuses the request. An
observer gets the `sound` and the `swing_animation` of PLC-PLA-003 only when the placement changes the
block.

The refresh carries the state after the turn of the request and its cascades, or a later state of the
same tick. The choice between these states is unspecified. For each position, a packet of a tick never
carries a state that is older than the state in an earlier packet of the tick. Thus, after the
acknowledgement, the client of the placer holds the state of the server at each position of the
refresh.

**PLC-TCK-007** (`source_suggested`, semantic, confidence medium). The held item changes at the turn of
the request, with the result of the turn:

- Outside creative mode, a placement takes one item from the held stack (PLC-INV-006). A refusal takes
  no item.
- The other results of the use of the item also occur at the turn. For example, a placement starts the
  cooldown of the `minecraft:use_cooldown` component. A refusal can start the use of a consumable item
  (PLC-INV-009).

A later request and each later packet of the tick read the held stack after this turn. Thus a refused
request keeps its item for a later request, and two requests never use one item. When a placement starts
a cooldown, a later request of the tick with the item gets the cooldown refusal of step 8. Section 10.2
(DEV-11) states the known defect of mcrs against this rule. Experiment E62.

## 5. The use of the clicked block

**PLC-INT-001** (`black_box_confirmed`, semantic). The use of the clicked block comes before a placement.
A chest, a barrel, a furnace, a crafting table, a lever, a button, a door, a trapdoor, a note block, a
sign and a cake act on the request with a block item in hand, and no block is placed.
This document does not state what each block does.

**PLC-INT-002** (`source_suggested_black_box_confirmed`, semantic). When the placer sneaks and either hand
holds an item, the clicked block does not act, and the placement goes on. The hand of the request has no
effect: with sneak, an empty main hand and an item in the off hand, the clicked block does not act. With
sneak and two empty hands, the clicked block acts. Experiment E54.

**PLC-INT-003** (`black_box_confirmed`, semantic). A light at the clicked position acts for an operator,
and its level changes. For another player, the result is a refresh and one acknowledgement.

**PLC-INT-004** (`black_box_confirmed`, semantic). When the clicked block acts, the placer gets a
refresh and one acknowledgement. Other packets of the block can come before or after the refresh.
Observers that track the actor receive `swing_animation` when cooldown and tick rules allow a swing
([arm-swing.md](arm-swing.md), `SWG-SRC-006`, `SWG-DST-001`), with single-packet emission under
DEV-3 (`design`, `deviation`; `SWG-SRC-007`, `SWG-STA-005`, `SWG-STA-004`).

**PLC-INT-005** (`source_suggested_black_box_confirmed`, semantic). In spectator mode, a block with a
screen opens it and no block changes. A chest is the tested case. On a portal block, the
spectator goes to the destination of the portal, or gets `spectator.cannot_teleport` in red in the overlay
position when the portal has no destination. Experiment E55.

**PLC-INT-006** (`source_suggested`, semantic). A block that acts without the held item acts only for the
hand value 0. With the hand value 1, a chest does not open, and the placement goes on. A block that acts
on the held item, such as a cake with a candle, acts for each hand. Experiment E54.

## 6. The held item

This section depends on the player inventory. Section 11 (U7) states this dependency.

**PLC-INV-001** (`black_box_confirmed`, semantic). The hand value 0 selects the selected hotbar slot, and
1 selects the off hand. The other hand has no effect on the request: a stick in the main hand does not
stop a block in the off hand, and an empty main hand does not fall back to the off hand.

**PLC-INV-002** (`black_box_confirmed`, semantic). The server handles `set_creative_mode_slot`,
`set_carried_item` and `use_item_on` in the order of arrival, in one burst too. The slot 36 is the first
hotbar slot, and 45 is the off hand. A later request uses the new item. An empty stack in the selected
slot gives PLC-REF-001.

**PLC-INV-003** (`black_box_confirmed`, semantic). In adventure mode, the `minecraft:can_place_on`
component must pass for the block at the clicked position, or the placement is refused. Creative mode
and survival mode ignore this component. Experiment E48.

**PLC-INV-010** (`source_suggested_black_box_confirmed`, semantic). In adventure mode, a held item without the
`minecraft:can_place_on` component is refused, as PLC-REF-001 states. The tested item is dirt with no
components. The same item in survival mode places the block. Experiment E48.

**PLC-INV-011** (`source_suggested_black_box_confirmed`, semantic). The test of PLC-INV-003 always reads
the block at the clicked position. This is also true when that block is replaceable, and the clicked
position is the target position. The test does not read the adjacent position or another block.
Experiment E48 gives these results with dirt in hand and the face up:

| `can_place_on` | Clicked block | Result |
|----------------|---------------|--------|
| `minecraft:stone` | stone | dirt at the adjacent position |
| `minecraft:air` | stone, with air at the adjacent position | refused |
| `minecraft:short_grass` | short grass over dirt | dirt at the clicked position, in place of the short grass |
| `minecraft:dirt` | short grass over dirt | refused |

**PLC-INV-012** (`source_suggested_black_box_confirmed`, semantic). The component is a list of block
predicates (STK-SHP-067). The component passes when at least one block predicate passes. Each block
predicate has the held-block form of PRED-BLK-005. Thus it tests `blocks`, `state` and `nbt`, and it
ignores `components` and `predicates`. Experiment E48 gives these results with dirt in hand:

| `can_place_on` | Clicked block | Result |
|----------------|---------------|--------|
| `{blocks: "minecraft:stone", state: {foo: "bar"}}` | stone | refused |
| `{blocks: "minecraft:oak_log", state: {axis: "w"}}` | oak log | refused |
| the block predicate of the first row, then `{blocks: "minecraft:stone"}` | stone | placed |
| `{blocks: "minecraft:white_banner", components: {"minecraft:custom_name": "x"}}` | white banner with no name | placed |

**PLC-INV-013** (`source_suggested_black_box_confirmed`, semantic). The reader of the component finds
an error in a block predicate at decode, not at use. STK-SHP-077 and STK-SHP-067 state these errors:

- a block id that the registry does not have;
- a tag that the registry does not have;
- an empty list.

The reader refuses the whole component and keeps no part of it. Thus, when the reader reads the
component, a held item cannot get such a block predicate. Section 11 (U14) states a tag that a later
reload removes. In experiment E48, the `item` command
gives a syntax error for each of the three values. A property name or a property value that the block
does not have is not a decode error. The block predicate decodes, and it fails at use (PRED-BLK-006,
PRED-BLK-007, PLC-INV-012).

**PLC-INV-014** (`source_suggested_black_box_confirmed`, semantic). The test `nbt` of a block
predicate reads the block entity at the clicked position. The subject tag is the saved data of that
block entity, with the keys of PRED-BLK-003. When the clicked position has no block entity, the block
predicate fails, also with `nbt: {}`. Experiment E48 gives these results with dirt in hand:

| `can_place_on` | Clicked block | Result |
|----------------|---------------|--------|
| `{blocks: "minecraft:stone", nbt: {}}` | stone | refused |
| `{blocks: "minecraft:white_banner", nbt: {id: "minecraft:banner"}}` | white banner | placed |
| `{blocks: "minecraft:white_banner", nbt: {id: "minecraft:chest"}}` | white banner | refused |

**PLC-INV-015** (`design`, deviation). Each request tests the current block state and the current
block entity at the clicked position. The result of an earlier request has no effect on a later
request. Reason: the result must depend only on the held item and the clicked block. Section 10
(DEV-4) states a difference of the reference.

**PLC-INV-004** (`black_box_confirmed`, semantic). The `minecraft:block_state` component sets the named
properties of the placed state. A value that the block does not have is ignored, and the placement uses
the normal state.

**PLC-INV-005** (`black_box_confirmed`, semantic). The `minecraft:custom_name` and `minecraft:container`
components go to the block entity of the placed block.

**PLC-INV-006** (`black_box_confirmed`, semantic). Outside creative mode, the count of the stack falls by
one. The placer gets `container_set_slot` before the acknowledgement. An observer gets `set_equipment`
after the block state. This document states only this observation. A later specification
of the use of an item owns this rule.

**PLC-INV-007** (`black_box_confirmed`, semantic). The block of an item can have another name. `redstone`
places `redstone_wire`, and `string` places `tripwire`.

**PLC-INV-008** (`source_suggested`, semantic). The `minecraft:block_entity_data` component goes to the
block entity of the placed block when its `id` is the type of that block entity. For a command block, a
lectern, a sign, a hanging sign, a spawner and a trial spawner, the player must also be in creative mode
with the permission level 2 or more. After this, the other components of the item go to the block entity,
so the default `minecraft:container` component of a chest replaces `Items`. Experiment
E44.

**PLC-INV-009** (`source_suggested`, semantic). When a placement is refused and the held block item has
the `minecraft:consumable` component, the server starts the use of the item, as the use of the item in
the air does. The refusal of PLC-INV-003 or PLC-INV-010 does not start this use. Experiment E56.

An item such as a flint and steel, an armor stand, a spawn egg or a painting also acts through this
packet. It is not a block item, and this document does not state it.

## 7. The state of the placed block

This section gives only the tested families. Section 11 (U3) states what remains unknown. The direction
words are the direction in which the placer looks. The rules and the rows that an experiment shows are
`black_box_confirmed`, kind semantic. The other rows of PLC-STA-004, and the redstone wire of
PLC-STA-006, are `unresolved`. Section 11 (U3) holds them.

**PLC-STA-001**. Direction from the yaw of the placer.

| Result | Tested blocks |
|--------|---------------|
| `facing` is the direction of the look | stairs, door, bed, fence gate |
| `facing` is the opposite direction | furnace, chest, trapdoor, carved pumpkin, repeater, glazed terracotta, lectern |
| `facing` is the direction after one quarter turn clockwise (south gives west) | anvil |

**PLC-STA-002**. Direction from the pitch of the placer. A pitch below -45 is up and a pitch above 45 is
down. Otherwise the direction is the horizontal direction of the look.

| Result | Tested blocks |
|--------|---------------|
| `facing` is the opposite of the direction | piston, dispenser |
| `facing` is the direction | observer |

**PLC-STA-003**. The sixteen rotation values come from the yaw. A sign and a banner use
`floor((yaw + 180) * 16 / 360 + 0.5) mod 16`. A skull uses `floor(yaw * 16 / 360 + 0.5) mod 16`.

**PLC-STA-004**. The state from the face and the cursor.

| Block | Face up | Face down | Side face |
|-------|---------|-----------|-----------|
| Slab, stairs | bottom half | top half | top half when cursor y is above 0.5, otherwise bottom half |
| Log, iron chain | `axis=y` | `axis=y` | the axis of the face |
| End rod, amethyst cluster | `facing=up` | `facing=down` | `facing` is the face |
| Lever, button | `face=floor`, `facing` is the look | `face=ceiling`, `facing` is the look | `face=wall`, `facing` is the face |
| Torch | `torch` | refused | `wall_torch`, `facing` is the face |
| Sign, banner | floor form | refused | wall form, `facing` is the face |
| Skull | floor form | floor form | wall form, `facing` is the face |
| Hopper | `facing=down` | `facing=down` | `facing` is the opposite of the face |
| Ladder, tripwire hook | refused | refused | `facing` is the face |
| Lantern | `hanging=false` | `hanging=true` | refused |
| Bell | `attachment=floor`, `facing` is the look | `attachment=ceiling`, `facing` is the look | `attachment=single_wall`, `facing` is the opposite of the face |
| Vine, glow lichen | see PLC-STA-004 | the surface is on the side of the clicked block | the surface is on the side of the clicked block |
| Pressure plate, rail, redstone, scaffolding | placed | refused | refused |

**PLC-STA-005**. A state with a `waterlogged` property holds water when the block at the target position
is a water source. Water at a level that is not a source, and lava, give `waterlogged=false`. A block
with no such property removes the water. A double slab has `waterlogged=false`, also when it comes from a
slab that holds water.

**PLC-STA-006**. A connected block takes its connections in the placement, and the neighbour updates in
the same tick. `block-connections.md` states which neighbours give a connection. Its rule CON-RUN-006
holds the tested cases: a fence, a pane, bars, a wall and a gate. The placer and the observer get
both changes in one `section_blocks_update`. A fence is the tested case for this packet. Stairs take
their shape from a neighbour, and the neighbour stays.

The connection rules never refuse a placement (CON-RUN-006). A block that `block-connections.md` does
not state gets no property from it. Its placed state comes only from the other rules of this section.

**PLC-STA-007**. A door or a trapdoor next to a powered block has `powered=true` and `open=true`.

## 8. Blocks that have more than one part

**PLC-PRT-001** (`black_box_confirmed`, semantic). A door, a bed and a tall plant place both parts in one
placement. There is one `sound`, at the target position. Both changes reach each player in one
`section_blocks_update` when they are in the same section. Otherwise each change has its own
`block_update`. The order of the two parts in the packet is unspecified.

**PLC-PRT-002** (`black_box_confirmed`, semantic). The target position takes the lower part of a door or
a tall plant, and the foot of a bed. The other part goes above it, or in the direction of the look for a
bed.

**PLC-PRT-003** (`black_box_confirmed`, semantic). The position of the other part must hold a replaceable
block. Otherwise the result is a refresh and one acknowledgement.

**PLC-PRT-004** (`black_box_confirmed`, semantic). Support:

| Block | Tested support |
|-------|----------------|
| Door | Stone, dirt, clay and glass pass. A bottom slab and no block refuse. |
| Tall grass, sunflower, pitcher plant | Dirt passes. Stone and clay refuse. |
| Small dripleaf | Clay passes. Stone and dirt refuse. |
| Bed | No support is necessary, at the foot or at the head. |

**PLC-PRT-005** (`black_box_confirmed`, semantic). The hinge of a door comes from its neighbours and the
cursor. Section 11 (U3) states what
remains unknown.

**PLC-PRT-006** (`black_box_confirmed`, semantic). A chest makes a pair with a neighbour chest of the
same `facing`. Both chests change, in one `section_blocks_update`: the new chest has `type=left` and the
old chest has `type=right`, for the tested placement. A chest with another `facing` stays `single`. When
the placer sneaks, the new chest stays `single`, unless the clicked block is the neighbour chest.

## 9. Several requests and the sequence

**PLC-SEQ-001** (`black_box_confirmed`, semantic). Requests that the server handles between two ticks get
one acknowledgement. It carries the highest sequence of those requests, whichever came last. A refused request counts too.

**PLC-SEQ-002** (`black_box_confirmed`, semantic). Each request gets its own refresh. Each placement
gets its own `sound` for an observer. Under DEV-3 (`design`, `deviation`), a tracking observer gets
one `swing_animation` only when [arm-swing.md](arm-swing.md) (`SWG-SRC-007`, `SWG-STA-005`,
`SWG-STA-004`) starts a swing. Block states that change in one tick use `PLC-PLA-002`.

**PLC-SEQ-003** (`black_box_confirmed`, semantic). Requests about 200 ms apart each get their own
acknowledgement.

**PLC-SEQ-004** (`black_box_confirmed`, semantic). A break and a placement in one tick share one
acknowledgement, with the highest sequence. This rule rests on one observation.

**PLC-SEQ-005** (`black_box_confirmed`, wire). The sequences 0, 1, 2147483646 and 2147483647 are valid.

**PLC-SEQ-006** (`source_suggested_black_box_confirmed`, semantic). A negative sequence closes the
connection with the translation key `disconnect.packetError`. The block is not placed, because the server
checks the sequence before it handles the request. A break handles the request before it
checks the sequence, so BRK-SEQ-005 breaks the block. Experiment E46.

## 10. Intentional deviations

### 10.1 Deviations

**DEV-1.**

- **Rule**: PLC-BRD-001, PLC-TEL-001.
- **Reference**: the placer also gets `system_chat` in the overlay position, with `build.tooHigh` and the
  argument 319, at any height.
- **Visible to the client**: yes. The player sees a height message that is not true.
- **Test**: a differential test ignores this one `system_chat`.

**DEV-2.**

- **Rule**: PLC-HGT-004.
- **Reference**: at the upper height limit with the face up, the placer gets the message two times. In
  each other case of PLC-HGT-004, the placer gets it one time.
- **Visible to the client**: no. The second message replaces the first in the overlay position.
- **Test**: a differential test counts one message.

**DEV-3.**

- **Rule**: PLC-PLA-007, PLC-INT-004, PLC-SEQ-002.
- **Reference**: vanilla sends two `swing_animation` packets per recipient when `use_item_on` starts a
  swing. Both accepted placements in the frozen-world probe start swings
  ([arm-swing.md](arm-swing.md), `SWG-E3`). `SWG-U1` records the open question about repeat triggers.
- **Reason**: [arm-swing.md](arm-swing.md) (`SWG-DEV-001`, `SWG-DEV-002`) removes duplicate packets
  and caps swings at one per actor per tick (`#906`).
- **Visible to the client**: yes, only through the raw packet count (`1` instead of `2`, or `0` on a
  repeat).
- **Bug reference**: none.
- **Test**: for two accepted placements in one tick by a placer with no active cooldown and no prior
  swing in that tick, a tracking observer present throughout both placements checks `1`
  `swing_animation` packet on the first placement and `0` on the repeat on `mcrs`, and `2` then `2`
  on vanilla.

**DEV-4.**

- **Rule**: PLC-INV-015.
- **Reference**: a value of the component keeps the result of its last test, with the block state of
  that test. A later test of the same block state gives the same result again. After a result that
  fails, the reference does not compare the block entity. Thus a stack that fails on a banner with no
  name also fails on a banner with a name that its `nbt` allows. Experiment E48 shows this one case.
- **Visible to the client**: yes. The reference refuses a placement that the component allows.
- **Bug reference**: none.
- **Test**: a differential test gives a new stack before each request of PLC-INV-003.

**DEV-5.**

- **Rule**: PLC-LOD-001.
- **Reference**: a read at a position that is not loaded loads or generates its column, and the
  server waits for the result (`block-simulation.md`, SIM-SET-003). Then the placement uses the real
  neighbours. This is true for the clicked position too.
- **Reason**: the tick never waits. A read of such a position as air gives a result that depends on
  the time of the load. A refusal keeps the world correct, and the refresh gives the true state back.
- **Visible to the client**: no, in normal play. Player tickets keep each column at a distance of 2 or
  less from the column of the player loaded (SIM-TICK-005). A position in reach and each of its
  neighbours are in these columns. A client that sends another request sees a refused placement.
- **Bug reference**: none.
- **Test**: a differential test sends no request whose positions are not loaded.

### 10.2 Known defects

The entries of this part are not deviations. Each entry states a known defect of mcrs. The rule states
the behaviour that mcrs must have, and the reference has this behaviour. A later change removes each
defect: each request runs to completion, with its block writes and its cascades, before the next request
starts. Each entry has the parts of a deviation entry, with these changes:

- **Defect** states what mcrs does. It replaces **Reason**.
- **Cases** states the inputs that show the defect.
- **Removal** states the condition that removes the defect.

**DEV-9.**

- **Rule**: PLC-ORD-002.
- **Reference**: step 7 of PLC-ORD-001 reads the clicked block at the turn, after each earlier request of
  the tick and its cascades.
- **Defect**: step 7 runs at the handling. It reads the clicked block before the turns of the tick.
- **Cases**: each case occurs in one tick, with no sneak.
  - One player places a chest at P and then clicks a face of P with a block item. The reference opens
    the chest, and no block is placed. In mcrs, P holds air at the handling, so no block acts. At the
    turn, the chest at P is not replaceable, so the block goes to the adjacent position.
  - A lever is at P. One player breaks the lever and then clicks P with a block item. The reference
    reads air at P, so the block goes to P. In mcrs, the lever acts at the handling, and no block is
    placed.

  With sneak and an item in a hand, the clicked block never acts (PLC-INT-002), so the result is the
  same.
- **Visible to the client**: yes, rarely. Each case needs an earlier request of the same tick, or its
  cascade, that changes the clicked block of a later request. The clicked block must act in one of the
  two states and not in the other.
- **Bug reference**: none.
- **Test**: a differential test sends no placement request whose clicked block an earlier request of the
  same tick changes, unless the placer sneaks with an item in a hand.
- **Removal**: step 7 runs at the turn of the request, as PLC-ORD-002 states.

**DEV-10.**

- **Rule**: PLC-ORD-002.
- **Reference**: the steps run in the order of PLC-ORD-001. The test of PLC-INV-003 refuses a request
  before step 9 and step 11. Its refusal does not start the use of a consumable item (PLC-INV-009). A
  refusal of step 9 or step 11 starts it.
- **Defect**: the steps that run at the handling and the steps that run at the turn do not keep the
  order of PLC-ORD-001. For example, step 9 can refuse a request before the test of PLC-INV-003, and
  step 11 refuses a request before step 10.
- **Cases**: the held item has the `minecraft:consumable` component and a `minecraft:can_place_on`
  component that fails in adventure mode. Its block is a block that the enabled features do not enable.
  The reference refuses the request at the test of PLC-INV-003, with no use of the item. mcrs can refuse
  it at step 9, and then the use of the item can start. No vanilla item has these components together.
- **Visible to the client**: yes, only for an item that a command or a data pack makes.
- **Bug reference**: none.
- **Test**: a differential test gives no such item.
- **Removal**: each step runs at the turn of the request, in the order of PLC-ORD-001, as PLC-ORD-002
  states.

**DEV-11.**

- **Rule**: PLC-TCK-007.
- **Reference**: the held item changes at the turn of the request, with the result of the turn. A
  placement uses its item before a later packet of the tick reads the stack, and a refused placement
  keeps its item for a later packet.
- **Defect**: outside creative mode, mcrs takes one item from the held stack at the handling, when the
  steps at the handling do not refuse the request. A later request and each other packet of the tick
  read the stack without this item. When the turn places the block, the placement uses this item. When
  the turn refuses the request, the item goes back:
  - to the slot of the hand, when that slot holds the empty stack or an alike stack with room
    (INV-INS-001);
  - else into the player inventory by the insert rule (INV-INS-001). An item that finds no room becomes
    an item entity at the placer (IEN-SPN-001).

  The slot packets of INV-SYN-003 then give the slot after the tick to the client. The other results of
  the use of the item occur after the turn, for example the cooldown of the `minecraft:use_cooldown`
  component. The use of a consumable item (PLC-INV-009) starts after the turn, and it can end one tick
  later than in the reference.
- **Cases**: each case occurs in one tick.
  - The held stack holds N items, and the placer sends more than N placement requests. The turn refuses
    one of the first N requests. The reference places a block for request N + 1, with the item that the
    refused request kept. mcrs refuses request N + 1 as an empty hand (PLC-REF-001).
  - The turn refuses a placement, and a later packet reads the held stack, for example a drop of an item
    or a click in a menu. That packet reads one item less than in the reference.
  - The held block item has the `minecraft:use_cooldown` component. The reference starts the cooldown at
    the first placement, so a later request with the item gets the cooldown refusal of step 8. In mcrs,
    the cooldown starts after the turn, so the later request can place a block.
- **Visible to the client**: yes, rarely. Each case needs a refusal at the turn, or a block item with a
  cooldown, and a later packet of the same tick that reads the held stack.
- **Bug reference**: none.
- **Test**: in one tick, a differential test sends no more placement requests than the held stack
  holds. After a placement request, it sends no other packet that reads the held stack in the same tick.
  It gives no `minecraft:use_cooldown` component to a block item.
- **Removal**: the held item changes at the turn of the request, with the result of the turn, as
  PLC-TCK-007 states.

**DEV-12.**

- **Rule**: PLC-TCK-001, and `block-breaking.md`, BRK-TCK-001.
- **Reference**: each break request has a turn in the request order, between the turns of the
  placement requests. At that turn, the break reads the world after each earlier request of the tick
  and its cascades.
- **Defect**: the break requests of a tick have no place in the request order. The server handles
  each request when its packet arrives, and it writes the block of a break at that moment. A placement
  writes its block only at its turn, after all packets of the tick. The steps of a break that read the block
  run at the handling of the break request, not at a turn. These steps read the world before the turns
  of the tick. They read the block writes of the earlier break requests of the tick, but not the
  cascades of these writes. Each break and its cascades complete before the first turn of a placement
  request. The placement requests keep their order and their turns.
- **Cases**: each case occurs in one tick. The requests can come from one player or from two players.
  - `short_grass` is at P. One player places stone on a face of the short grass, and then breaks P. The
    reference places the stone at P and then breaks it, so P holds air. In mcrs, the break removes the
    short grass first. At the turn, P holds air and is the target position, so P holds stone. An
    observer gets the `level_event` of the short grass, not of the stone.
  - One player places a torch on the top face of stone, and then breaks the stone. In the reference,
    the cascade of the break removes the torch, and the torch drops one item (`block-connections.md`,
    E13). In mcrs, the stone breaks first. At the turn, the torch has no support, so the turn refuses
    the placement (PLC-REF-001). No torch drops.
  - `oak_slab[type=bottom]` is at P. One player places `oak_slab` on the top face of P, and then breaks
    P. The reference makes `oak_slab[type=double]` and breaks it, so P holds air. In mcrs, the bottom
    slab breaks first. At the turn, P holds air and is the target position, so P holds
    `oak_slab[type=bottom]`. In survival mode, the drops also differ.
  - A torch is on stone at P. One player breaks P, and then breaks the torch. The cascade of the first
    break removes the torch, so the reference reads air at the second break. In mcrs, the second break
    reads the torch. An observer gets a second `level_event`, with the state of the torch. In survival
    mode, the drops can also differ.

  A break request that comes before a placement request in the request order gives the result of the
  reference. The second example of PLC-TCK-001 is such a case.
- **Visible to the client**: yes, rarely. Each case needs a break request after a placement request
  in one tick, or two break requests in one tick where the cascade of the first changes the second.
- **Bug reference**: none.
- **Test**: in one tick, a differential test sends no break request after a placement request. It
  sends no break request at a position that the cascade of an earlier break of the tick changes.
- **Removal**: each break request runs whole at its turn in the request order, as PLC-TCK-001 and
  BRK-TCK-001 state.

**DEV-13.**

- **Rule**: PLC-ORD-002.
- **Reference**: the test of PLC-INV-003 reads the clicked block at the turn, after each earlier request
  of the tick and its cascades.
- **Defect**: the test runs at the handling. It reads the clicked block before the turns of the tick. It
  reads the block writes of the earlier break requests of the tick (DEV-12). It also reads the writes of
  the earlier debug stick requests of the tick (`debug-stick.md`, DBG-SET-001). It does not read the
  cascades of these writes, and it does not read the placements of the tick.
- **Cases**: each case is in adventure mode, with a held item that has the `minecraft:can_place_on`
  component.
  - An earlier placement of the tick changes the clicked block. For example, another player places
    stone at P, and the placer then clicks P with an item that the component allows on stone. The
    reference allows the request. mcrs tests the block at P before the turn of the stone, and refuses
    the request when the component does not allow that block. The reverse case also occurs: mcrs
    allows a request that the reference refuses.
  - The cascade of an earlier request changes the clicked block. For example, a break of dirt removes
    the short grass above it. The reference tests air at the position of the short grass, and mcrs
    tests the short grass.

  A refusal of the test gives a refresh and one acknowledgement, and the held item does not change.
  When the test allows the request, the turn can place the block.
- **Visible to the client**: yes, rarely. A player in adventure mode cannot break a block. Thus another
  player, or an earlier placement of the placer, must change the clicked block in the same tick.
- **Bug reference**: none.
- **Test**: in adventure mode, a differential test sends no request with the `minecraft:can_place_on`
  component whose clicked block another request of the same tick, or its cascade, changes.
- **Removal**: the test of PLC-INV-003 runs at the turn of the request, as PLC-ORD-002 states.

## 11. Unresolved

Each item names the experiment that decides it.

- **U2**: the support rule of each block. Experiment E41. Part 1 of `block-support.md` states the support
  test of the blocks of its section 5.
- **U3**: the state of each block family, the hinge of a door with another `facing`, and the block
  families that this document does not test. This includes the rows of PLC-STA-004 that no experiment shows. A block that attaches to a neighbour, such as a lantern or a torch, can try other directions
  in the order of the look when the clicked face does not hold it. So a refusal in PLC-STA-004 can
  depend on the neighbours. Experiment E42.
- **U4**: `pale_hanging_moss`. An experiment replaced it, but the block definition has no
  `minecraft:replaceable` component, and the reference does not replace it. The moss had no support in the
  experiment, and it possibly broke before the request. Experiment E43.
- **U7**: the player inventory. Each placement needs the held item, and so do sections 3, 5,
  6, 7 and 8. Without it, a server
  can state only the refusals of sections 4.1 to 4.4, the refresh and the acknowledgement of section 9.
  `inventory.md` states what `set_creative_mode_slot` accepts (INV-CRE-003, INV-CRE-004). This document
  tests only the slots 36 and 45, and a stack with no components.
- **U9**: the box of a player that sneaks, swims or has another pose. All experiments used a player that
  stands. Experiment E47.
- **U14**: a held item has `can_place_on` with a tag, and a later reload removes that tag. The
  reference suggests that the block predicate keeps the members of the tag from before the reload.
  The behaviour that mcrs must have is not decided. Experiment E58.
- **U12**: a `moving_piston` at the clicked position changes to air in the one tested case. This looks
  like an accident, and this document does not state it.
- **U15**: a command that sets a block in the same tick as a placement request. PLC-TCK-001 states only
  the turns of break requests and placement requests. The reference runs a chat command between two
  ticks, as a task outside the queue of the requests (`block-simulation.md`, SIM-TICK-001). Experiment
  E59.
- **U13**: an experiment places a block on an armor stand, a minecart, a boat, an end crystal and a falling
  block. The reference refuses these placements (PLC-ENT-001). Experiment E57.

## 12. Experiments

Use a vanilla server of the game version of `assets/minecraft/version.json`, with
`online-mode=false`, `level-type=minecraft:flat` and `network-compression-threshold=-1`. Use
`spawn-protection=0`, except where a step states another value. Set the game rule `spawn_mobs` to false.
Connect one scripted client as the placer and one as the observer, both in creative mode. Put the placer
at `(0.5, -60, 0.5)` with yaw 0, and the observer at `(8.5, -60, 8.5)`, except where a step states
another position. Give each client the item with `item replace`. Before each step, set the blocks with
`setblock`, and read the packets that arrive after the step.

A mob that `kill` removes stays a blocker for about one second. Use a new position for each mob.

| Experiment | Steps | Item |
|------------|-------|------|
| E41 | Place each block item on stone, dirt, sand, glass and a bottom slab, on each face. | U2 |
| E42 | Place each block item at yaw 0, 90, 180 and -90, and at pitch -90, -46, -44, 0, 44, 46 and 90, on each face, with each cursor half. Place a door with each `facing`. | U3 |
| E43 | Attach `pale_hanging_moss` under leaves. Send a request on it with dirt. | U4 |
| E44 | Set an operator level of 1, 2 and 4 in `ops.json`. Place the blocks of PLC-REF-002 in creative and survival mode. Place a chest with `minecraft:block_entity_data` and an empty `minecraft:container`, and a sign with `minecraft:block_entity_data`, at each level. | PLC-REF-002, PLC-INV-008 |
| E45 | Send a request above the height limit in the area of spawn protection. Hold a stick on a position with an entity. Place a block with no support on a block that is not replaceable. | PLC-ORD-001 |
| E46 | Send the sequence -1 for a break and for a placement, three times each, with a clean area each time. Read the block. | PLC-SEQ-006 |
| E47 | Set each pose. Send a request whose block overlaps the box of the player. | U9 |
| E48 | In adventure mode, run `item replace` with dirt before each request. Use each `can_place_on` value of PLC-INV-011, PLC-INV-012 and PLC-INV-014, and no component. Send each request with face up. Read the block with `execute if block`. Repeat with no component in survival mode. Give one stack with `nbt: {CustomName: "a"}`. Send a request on a white banner with no name. Send a request with the same stack on a white banner with the name `a`. Run `item replace` with an unknown block id, an unknown tag and an empty list. The scenario is `tools/mcrs_minecraft_probe/scenarios/can_place_on.json`, and the trace is `tools/mcrs_minecraft_probe/traces/can_place_on.json`. | PLC-INV-003, PLC-INV-010 to PLC-INV-014, DEV-4 |
| E49 | Start a world without the experimental features. Hold an item of such a feature with `item replace`. Send a request. | PLC-REQ-006 |
| E50 | Load a data pack that removes `short_grass` from the tag `minecraft:replaceable` and adds `dandelion`. Send a request on both. | PLC-TGT-002 |
| E51 | Hold a fern on a fern, short grass on short grass, glow lichen on glow lichen with one face, and stone on sculk vein. | PLC-TGT-006, PLC-TGT-007 |
| E52 | Send a cursor value of 9. Read the server console. | PLC-CUR-002 |
| E53 | At `y=319`, send a request with face up and a pig at the target. Send it with face north. Send it with a stick. Send it with flint and steel and with a fire charge. | PLC-HGT-004 |
| E54 | Sneak with an empty main hand and dirt in the off hand. Send hand 0 on a chest. Without sneak, send hand 1 with dirt on a chest. | PLC-INT-002, PLC-INT-006 |
| E55 | In spectator mode, send a request on a nether portal and on an end portal. | PLC-INT-005 |
| E56 | Hold glow berries. Send a request on stone with no space above. In adventure mode, send a request on stone with glow berries that have no `can_place_on`. | PLC-INV-009 |
| E57 | Put each entity at the centre of the target position, and send a request. Read the entity position with `data get entity` before the request. | U13, PLC-ENT-001 |
| E58 | Load a data pack with the block tag `test:base` that holds stone. Give a stack with `can_place_on` for `#test:base`. Remove the tag, and run `reload`. In adventure mode, send a request on stone. | U14 |
| E60 | Freeze the game. Put the placer so that its box overlaps the target position. Send `use_item_on` with dirt, and then a movement that moves the box out of the target position, with no tick between them. Read the block. Do it again with the movement first. | PLC-TCK-004 |
| E61 | Freeze the game. Two players click the top face of one `oak_slab[type=bottom]` with `oak_slab`, with no tick between the requests. Read the block at the slab and above it. Then set stone at P. One player places dirt on the top face of the stone, and then dirt on the top face of P + up, with no tick between the requests. Read the blocks at P + up and P + 2up. | PLC-TCK-001 |
| E62 | Freeze the game. In survival mode, hold a stack of one dirt. Put a pig on the top face of stone at P. Send a request on the top face of P, and then a request on the top face of stone at Q, with no tick between them. Read the blocks at P + up and Q + up, and the held slot. Then give two dirt with the component `minecraft:use_cooldown` and `seconds: 1`. Send two requests on stone at two positions, with no tick between them. Read the blocks. | PLC-TCK-007 |
| E63 | Connect the vanilla client through a proxy that records each packet. Set the pitch to 45. Press the use key for one client tick on the top face of stone. Use these pairs of main hand and off hand: stick and stone, nothing and stone, stone and stone, stick and nothing, nothing and nothing, snowball and stone. Do the first pair again in survival mode. In survival mode, use a bow and stone, with no arrow. Hold the use key for 20 client ticks with a stick and stone. Do it again with the attack key down too. With stone in both hands, set the pitch to 90 and click the block below the placer. Click a chest with an empty main hand and with a stick, and stone in the off hand. In adventure mode, use dirt and stone. In spectator mode, use a stick and stone. Read the hand, the position, the face, the cursor and the sequence of each packet between two `client_tick_end` packets. The input is `tools/vanilla-client/scenarios/use-both-hands.txt`. | PLC-HND-001 to PLC-HND-006 |
| E59 | Freeze the game. Send a chat command `setblock` that removes stone at P + E. Without a tick between them, place `oak_fence` at P. Read the fence. Do it again with the placement first. | U15 |
