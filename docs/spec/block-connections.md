# Block connections: behavioural specification

| Field | Value |
|-------|-------|
| Version | see `assets/minecraft/version.json` |

A fence, a glass pane, bars, a wall and a fence gate change their shape with their neighbours. This
document states which neighbour gives a connection, what the connection does to the block state, and
when the state changes. It states only what a player, a client, a data file and a save file can see.

The machinery that delivers a shape update to a block is in `block-simulation.md`, section 4
(SIM-SHP-001 to SIM-SHP-004). The face tests of a support shape are in `block-support.md`, section 1
(SUP-FACE-001, SUP-FACE-002). The states that a placement gives are in `block-placing.md`
(PLC-STA-006).

## 0. Conventions

### 0.1 Terms

- **Subject**: the block at the position P whose connections this document states: a fence, a pane,
  bars, a wall or a fence gate.
- **Side**: one of the four horizontal directions `W`, `E`, `N` and `S`, as `block-simulation.md`,
  section 0.3, defines them. The property of the state with that name holds the connection of the
  side. `D` and `U` are down and up.
- **Neighbour at a side**: the state at P + side.
- **Side height**: the value of the property of a side of a wall. It is `none`, `low` or `tall`.
- **Connected**: a side of a fence, a pane or bars is connected when its property is `true`. A side of a
  wall is connected when its side height is `low` or `tall`.
- **Fence**: a block of the tag `#minecraft:fences`. **Wooden fence**: a block of the tag
  `#minecraft:wooden_fences`. **Other fence**: a fence that is not a wooden fence.
- **Gate**: a block of the tag `#minecraft:fence_gates`. The **axis** of a gate is the axis of its
  `facing` property: `north` and `south` give the axis `z`, `east` and `west` give the axis `x`.
- **Pane**: `glass_pane` and each block `<colour>_stained_glass_pane`, for the sixteen colours.
- **Bars**: a block of the tag `#minecraft:bars`.
- **Wall**: a block of the tag `#minecraft:walls`.
- **Full face**: a face of the support shape of a state that passes the test `full` of SUP-FACE-001.
  The support shape is SUP-FACE-002.
- **Excepted block**: a block of the set of CON-DATA-001. An excepted block gives no connection by its
  faces.
- **Bottom area**: the face area of the collision shape of a state on its bottom face, as
  `block-support.md`, section 0.1, defines a face area. It is a set of points on the square of 16 × 16
  sixteenths. The axes of the square are `x` from west to east and `z` from north to south.
- **Post area**: the square from 7 to 9 on both axes of the bottom area.
- **Arm area of a side**: the strip from 7 to 9 across the side, from the centre to the edge of the
  side. For `E`: `x` from 7 to 16 and `z` from 7 to 9. For `W`: `x` from 0 to 9 and `z` from 7 to 9.
  For `S`: `z` from 7 to 16 and `x` from 7 to 9. For `N`: `z` from 0 to 9 and `x` from 7 to 9.
- **Covers**: a bottom area covers an area when it holds each point of that area.
- **Outline shape**: the set of boxes that the client draws as the selection box of a block state.
- **Wall lid shape**: the shape of the state at P + U that CON-WALL-002 and CON-WALL-003 read. It is
  the outline shape when the block at P + U is in the tag `#minecraft:wall_side_shape_override`.
  If not, it is the collision shape. The **bottom area** of a wall lid shape is its face area on its
  bottom face.
- **Calculated property**: a property of a subject that sections 1 to 4 give. These are the property of
  each side, `up` of a wall and `in_wall` of a gate.
- **Line**: the set of connected sides of a wall is a line when it is exactly `W` and `E`, exactly
  `N` and `S`, or all four sides.

### 0.2 Provenance

- `black_box_confirmed`: shown by an experiment on a vanilla server. The experiments of section 8
  wrote the fixture `crates/rules/world/mcrs_minecraft_block_support/tests/fixtures/vanilla/connections.txt`. A
  line of the fixture that starts with `#INVALID` or `#UNSTABLE` is void; the text in brackets gives
  the reason and the valid repeat. E13 wrote the trace
  `tools/mcrs_minecraft_probe/traces/block_same_tick.json`. E14 wrote the trace
  `tools/mcrs_minecraft_probe/traces/block_set_properties.json`.

  Each row of the fixture is one step: `<case> | <op> | <expect>`. Consecutive rows with the same
  case share one world, and each case starts with air at each position. The operation is a
  `/setblock` (`init`, `set`, `strict` or `remove`), a placement by a player (`place`), the opening of
  a container by a player (`open`) or a number of game ticks (`wait`). The expectation lists states
  at offsets from P, for example `P=oak_fence[east=true,...]` or `E=stone`. The header of the fixture
  gives the full grammar. A line that starts with `## ` starts a section of the fixture, and this
  document cites the sections.
  A row that a block tick decides, and not a connection, is void with `#UNSTABLE`. Its reason names
  the rule of `block-support.md` that gives the result, for example SUP-CACTUS-001.
- `derived`: a consequence of other rules of this document. No record shows it on its own.
- `design`: a choice of mcrs. The rule states the reason.
- `unresolved`: not decided. Section 7 collects these items.

### 0.3 ID prefix

Rules of this document have the prefix `CON-`. The topics are these:

- `FENCE`: the sides of a fence.
- `PANE`: the sides of a pane and of bars.
- `WALL`: the sides and the post of a wall.
- `GATE`: the `in_wall` property of a gate.
- `RUN`: when a connection is calculated.
- `DATA`: the data that the rules read.

## 1. Fences

**CON-FENCE-001** (`black_box_confirmed`, semantic, confidence high). A side of a fence is connected
when the neighbour at that side satisfies one of these conditions:

1. The neighbour is a wooden fence, and the subject is a wooden fence.
2. The neighbour is an other fence, and the subject is an other fence.
3. The neighbour is a gate, and the axis of the gate is not the axis of the side. For the sides `E` and
   `W`, the gate has `facing=north` or `facing=south`. For the sides `N` and `S`, the gate has
   `facing=east` or `facing=west`. The `open` and `in_wall` properties of the gate do not matter.
4. The neighbour is not an excepted block, not a fence and not a gate, and the face of the neighbour
   that looks at P is a full face.

If not, the side is not connected.

Observed (fixture, sections 1, F, F2 and G):

- `oak_fence` next to `nether_brick_fence`, and the reverse: no connection.
- A fence next to `glass_pane`, `iron_bars`, `copper_bars`, `cobblestone_wall` and `andesite_wall`:
  no connection. Their faces are not full.
- Condition 4 gives a connection to: stone, glass, ice, `honey_block`, `soul_sand`, `snow[layers=8]`,
  the back of stairs, a double slab, a closed door whose panel looks at P, an open trapdoor whose
  panel looks at P, a piston that is not extended, the back of an extended piston, the plate of a
  piston head that looks at P, and a composter.
- Condition 4 gives no connection to: `light`, `structure_void`, a chest, a cauldron, a hopper,
  farmland, `dirt_path`, `snow[layers=7]`, a cactus, a chain, a lantern, a bed, a sign, a lectern, a
  carpet, a pressure plate, water and lava.

**CON-FENCE-002** (`black_box_confirmed`, semantic, confidence high). The states at P + U and at P + D
do not change the sides of a fence (fixture, section 1.6). The `waterlogged` property of a fence does
not change its sides, and a side does not change `waterlogged` (fixture, section F6).

## 2. Panes and bars

**CON-PANE-001** (`black_box_confirmed`, semantic, confidence high). A side of a pane or of bars is
connected when the neighbour at that side satisfies one of these conditions:

1. The neighbour is a pane, bars or a wall.
2. The neighbour is not an excepted block, not a fence and not a gate, and the face of the neighbour
   that looks at P is a full face.

If not, the side is not connected.

Observed (fixture, sections 3, F and G):

- A pane and bars next to each fence, and next to each gate `facing` and `open` value: no connection.
- Condition 1 gives a connection to `glass_pane`, `white_stained_glass_pane`, `iron_bars`,
  `copper_bars`, `cobblestone_wall` and `andesite_wall`.
- Condition 2 gives the connections of CON-FENCE-001, condition 4, for each candidate of the
  fixture.

## 3. Walls

**CON-WALL-001** (`black_box_confirmed`, semantic, confidence high). A side of a wall is connected
when the neighbour at that side satisfies one of these conditions:

1. The neighbour is a wall, a pane or bars.
2. The neighbour is a gate, and the axis of the gate is not the axis of the side, as CON-FENCE-001,
   condition 3, states it.
3. The neighbour is not an excepted block, not a fence and not a gate, and the face of the neighbour
   that looks at P is a full face.

If not, the side height is `none`. A wall next to each fence has no connection (fixture, section 4.1).

**CON-WALL-002** (`black_box_confirmed`, semantic, confidence high). The side height of a connected
side is `tall` when the bottom area of the wall lid shape covers the arm area of that side. If not, the
side height is `low`.

The wall lid shape is the collision shape, not the support shape, except for a block in
`#minecraft:wall_side_shape_override` (CON-DATA-002). That block gives its outline shape. The excepted
blocks are not excepted here.

Observed (fixture, sections 4.3, F3, G, H and I):

- An empty bottom area covers nothing: a top slab, a top trapdoor, stairs with `half=top`, a lantern
  with `hanging=true`, a chain with `axis=x` or `axis=z`, and a block with no collision shape.
- Each arm area is covered by: stone, glass, leaves, a bottom slab, a bottom trapdoor, stairs with
  `half=bottom`, `soul_sand`, a carpet, a lectern and `honey_block`.
- A closed gate covers the arm areas of the two sides across its axis, and not the two along it.
- A door covers no arm area.
- A chest and a cake cover the post area and no arm area.
- Leaves above a wall make its sides `tall`.

The collision shape of `honey_block` does not reach the edges of the block. Its outline shape is the
full block. The block is in `#minecraft:wall_side_shape_override`, so its wall lid shape is the full
block. Section I of the fixture records `honey_block` above `cobblestone_wall` and above `tuff_wall`.
The walls have connected sides at `E` and `W`, at all four sides, or at `E` only. Each connected side
becomes `tall`. For a line, `up` stays `false`. Sections 4.3 and H hold older records of
`honey_block` that are void (`#INVALID`).

**CON-WALL-003** (`black_box_confirmed`, semantic, confidence high). The `up` property of a wall is
calculated after its sides, in this order:

1. If the block at P + U is a wall with `up=true`, `up` is `true`.
2. If the connected sides are not a line, `up` is `true`.
3. If two opposite connected sides are both `tall`, `up` is `false`.
4. If the block at P + U is in the tag `#minecraft:wall_post_override`, or if the bottom area of
   the wall lid shape covers the post area, `up` is `true`.
5. If not, `up` is `false`.

Observed (fixture, sections 4.2, 4.3, 4.4, F3, G, H and I):

- No connected side, one side, two sides that are not opposite, or three sides: the wall has a post.
- The sides `E` and `W` and nothing above: no post.
- Section I, E8: the wall below has the connected sides `E` and `W`, or all four sides. The wall
  above has the connected sides `E` and `W` and `up=true`. The sides `E` and `W` below become
  `tall`, and step 1 gives `up=true`.
- Section I, E8: the same walls below have a wall above with the connected sides `E` and `W` and
  `up=false`. The sides `E` and `W` below become `tall`, and step 3 gives `up=false`.
- Section I, E8: the wall below has the connected sides `E` and `W`. The wall above has the
  connected sides `N` and `S` and `up=false`. The sides below stay `low`, and step 4 gives `up=true`.
- A torch, a sign, a banner, a pressure plate, tripwire or `brown_mushroom` above: a post. These
  blocks are in `#minecraft:wall_post_override` (CON-DATA-002). `short_grass` above, which is not in
  the tag and has no collision shape: no post.
- A pane, bars, a fence, an end rod, a lantern with `hanging=false`, a chain with `axis=y`, a
  lightning rod, a flower pot, a hopper, a chest, a cake or a wall with `up=true` above: the post
  comes back.
- Stone, glass, leaves, a bottom slab, a carpet, a lectern, `soul_sand`, `honey_block` or a closed
  gate across the line above: the sides are `tall` and the post stays away.
- Three connected sides of which two opposite sides are `tall`: a post (section F3).

**CON-WALL-004** (`black_box_confirmed`, semantic, confidence high). The state at P + D does not change
a wall (fixture, section F4). A wall below a wall reads only the arm areas and the post area of the
wall above it, as CON-WALL-002 and CON-WALL-003 state (fixture, section 4.5).

## 4. Fence gates

**CON-GATE-001** (`black_box_confirmed`, semantic, confidence high). The `in_wall` property of a gate
is `true` when a wall is at one of the two sides across the axis of the gate, or at both. For a gate
with `facing=north` or `facing=south`, these sides are `W` and `E`. For a gate with `facing=east` or
`facing=west`, these sides are `N` and `S`.

Observed (fixture, sections 5 and F5): a fence at these sides, a wall at the two sides along the
axis, and a wall at P + U or P + D keep `in_wall` false. With walls at both sides, `in_wall` stays
`true` until the second wall goes.

## 5. When a connection is calculated

**CON-RUN-001** (`black_box_confirmed`, semantic, confidence high). A set of a subject with
`setblock` and without `strict` writes this state at P:

1. Each property that the command lists has the value of the command. This is true for each property
   of the subject, for example a side, `up`, `in_wall`, `waterlogged`, `facing` and `open`.
2. Each calculated property that the command does not list has the value that sections 1 to 4 give
   from the neighbours at that time. This calculation does not read the listed calculated properties.
   It reads the listed values of the other properties, for example `facing` of a gate.
3. Each other property has its default value.

A listed value of a calculated property stays only until a shape update reaches P (CON-RUN-002,
CON-RUN-003). The set itself can cause such an update. The set makes shape updates around P
(`block-simulation.md`, note "Block changes by commands"). A neighbour that changes because of these
updates makes a shape update back to P. Thus a listed side does not stay when its neighbour connects
to P because of the set. No shape update changes a property that is not calculated, for example
`waterlogged`.

A set with `strict` calculates no property. Each listed property has its value, and each other
property has its default value. The set makes no shape update.

Observed (fixture, sections 2.1, F6, F7 and I, and E14):

- Stone does not change when a subject is set next to it. Thus `oak_fence` with no properties next to
  stone gets `east=true`, and `oak_fence[east=false]` next to stone keeps `east=false`.
- `oak_fence[north=true]` with nothing at the north keeps `north=true`. `oak_fence` with `strict` next
  to stone keeps `east=false`.
- With stone at `E` and `W`, `cobblestone_wall[east=none]` gets `east=none`, `west=low` and `up=false`.
  The `up` value comes from the calculated sides `E` and `W`, not from the listed side.
  `cobblestone_wall[up=true]` gets `east=low`, `west=low` and `up=true`.
- `cobblestone_wall[up=false]` with no neighbours keeps `up=false`. `oak_fence_gate[facing=north,in_wall=true]`
  with no wall next to it keeps `in_wall=true`.
- Section I: a wall at P + U keeps its listed `up`. The wall at P changes and makes a shape update from
  `D`, which changes no wall (CON-WALL-004).
- With walls at `E` and `W`, the walls connect to P because of the set. `cobblestone_wall[east=none]`
  and `cobblestone_wall[up=true]` get `east=low`, `west=low` and `up=false`.
  `oak_fence_gate[facing=north,in_wall=false]` gets `in_wall=true`. With a wall at `E` only,
  `cobblestone_wall[east=tall]` gets `east=low` and `up=true`.
- With walls at `E` and `W`, `oak_fence_gate[facing=east]` gets `in_wall=false`. The calculation reads
  the listed `facing`.
- `oak_fence` at `E` has `west=false`, and `oak_fence[east=false]` at P gets `east=true`. When
  `oak_fence[west=true]` at `E` comes from a `strict` set, it does not change, and P keeps `east=false`.
- `oak_fence[waterlogged=true]` and `glass_pane[waterlogged=true]` next to stone, and
  `cobblestone_wall[waterlogged=true]` between walls, keep `waterlogged=true`. Their sides connect.

**CON-RUN-006** (`black_box_confirmed`, semantic, confidence high). A placement by a player
calculates each calculated property of the placed subject from the neighbours at that time. The values
are the values of a set without `strict` that lists no calculated property (CON-RUN-001). The other
properties come from `block-placing.md`, section 7, for example `facing` of a gate and `waterlogged`
(PLC-STA-005).

The rules of this document never refuse a placement. Each combination of neighbours gives a state of
the subject. A placed block that is not a subject gets no property from this document, and its state
comes only from `block-placing.md`.

A placement is a set, so each neighbour gets a shape update in the same tick (PLC-STA-006). Thus the
neighbour calculates its side to P again, as CON-RUN-002 states. The placed subject and a subject
next to it get their new states together. PLC-LOD-001 states the placement when a neighbour is not
loaded. PLC-TCK-001 and PLC-TCK-002 state a placement after a break in the same tick.

Observed (fixture, section J, E11): a player places a fence, a pane, bars, a wall and a gate. The
neighbour at `E` is air, stone, a wall, a fence or a pane. Each placed state is the state of
CON-FENCE-001, CON-PANE-001, CON-WALL-001 and CON-GATE-001. A fence placed next to a fence connects
both fences. A pane placed next to a pane connects both panes.

**CON-RUN-002** (`black_box_confirmed`, semantic, confidence high). A shape update from a side
calculates the connection of that side again, from the neighbour at that side. The connections of the
other three sides stay as they are. For a gate, an update from a side across its axis calculates
`in_wall` again from the two sides across the axis (CON-GATE-001).

For a wall, the update then calculates the side height of each connected side again (CON-WALL-002).
It also calculates the `up` property again (CON-WALL-003). Both calculations read the block at P + U
at that time. Thus a side update can change the side height of a side that has the same neighbour.

Observed (fixture, sections 2.1 and F7): `oak_fence[north=true]` with nothing at the north keeps
`north=true` when stone is set at the south, and `oak_fence[east=false]` next to stone gets
`north=true` and keeps `east=false` when stone is set at the north.

Observed (fixture, section J, E12): each case sets the block at P + U with `strict`, so the wall
below keeps its old side heights. Then a block is set at a side of the wall below.

- The wall has `east=low` and `west=low`, with stone above. A wall at `N` gives `north=tall`,
  `east=tall`, `west=tall` and `up=true`.
- The wall has `east=tall` and `west=tall`, with air above. Stone at `N` gives `north=low`,
  `east=low`, `west=low` and `up=true`.
- The wall has `east=tall` and `west=tall`, with air above. The removal of the wall at `E` gives
  `east=none`, `west=low` and `up=true`.

**CON-RUN-003** (`black_box_confirmed`, semantic, confidence high). A shape update from `U`
calculates the side height of each connected side of a wall and its `up` property again (fixture, section
F3: stone above the wall removed, each `tall` side becomes `low`). A shape update from `D` or `U`
changes no side of a fence (CON-FENCE-002) and no property of a gate (CON-GATE-001). For a pane and
bars this is `derived`: CON-PANE-001 reads only the neighbour at the side.

**CON-RUN-004** (`black_box_confirmed`, semantic, confidence high). A change of the neighbour in its
cell is a shape update as a set or a removal is. Stone replaced by leaves disconnects the side, leaves
replaced by stone connects it (fixture, section 2.5). A gate that opens or closes keeps its axis, so
the sides next to it do not change (fixture, section 2.2). A trapdoor that opens or closes changes its
panel, so the side next to it changes with CON-FENCE-001, condition 4 (fixture, section 2.3).

**CON-RUN-005** (`black_box_confirmed`, semantic, confidence high). A side that changes is a change of
the block state at P. An observer that looks at P gives a pulse when a side changes, and no pulse when a
neighbour changes without a change of a side (fixture, section G2).

## 6. Data

**CON-DATA-001** (`design`, data, confidence high). The excepted blocks are these: `barrier`,
`carved_pumpkin`, `jack_o_lantern`, `melon`, `pumpkin`, each block of `#minecraft:shulker_boxes` and
each block of `#minecraft:leaves`. The data pack has no tag for this set, so mcrs keeps the set as data
of the behaviour, with the tags read from the data pack. The leaves have an empty support shape
(SUP-FACE-001), so their faces give no connection also without this set. The set names the leaves for
a data pack that gives leaves a support shape. Such a data pack keeps the vanilla result.

Observed (fixture, sections 1, 3, 4.1 and J): a fence, a pane, bars and a wall next to `barrier`,
`pumpkin`, `carved_pumpkin`, `jack_o_lantern`, `melon`, `shulker_box` (closed and open),
`white_shulker_box`, `oak_leaves` and `azalea_leaves` have no connection at that side. A `conduit`
gives no connection either, because its faces are not full.

**CON-DATA-002** (`design`, data, confidence high). The tags `#minecraft:fences`,
`#minecraft:wooden_fences`, `#minecraft:fence_gates`, `#minecraft:walls`, `#minecraft:bars`,
`#minecraft:shulker_boxes`, `#minecraft:leaves`, `#minecraft:wall_post_override` and
`#minecraft:wall_side_shape_override` come from the loaded data pack. A data pack that changes a tag
changes the connections. The panes have no tag in the data pack, so mcrs names them by their block ids.

The rules of this document read only these tags, the block states and their shapes. The loot tables
and the items do not change a connection, a shape update or the placement of a subject.

In the shipped data pack, `#minecraft:wall_post_override` holds `torch`, `soul_torch`,
`redstone_torch`, `copper_torch`, `tripwire`, `cactus_flower`, `brown_mushroom`, `red_mushroom`, the
signs, the banners and the pressure plates. `#minecraft:bars` holds `iron_bars` and the copper bars.
`#minecraft:wall_side_shape_override` holds `honey_block`.

## 7. Unresolved

None.

## 8. Experiments

Use a vanilla server of the game version of `assets/minecraft/version.json`, with
`online-mode=false` and `level-type=minecraft:flat`, in creative mode. E1 to E8, E10 and E12 send
commands to the console only. E14 joins one client of `tools/mcrs_minecraft_probe` and sends commands to
the console only. E9 and E11 also need one scripted client of `tools/mcrs_minecraft_probe`,
and E13 needs two. The scenario of E9, E11 and E12 is
`tools/mcrs_minecraft_probe/scenarios/block_connections.json`. The scenario of E13 is
`tools/mcrs_minecraft_probe/scenarios/block_same_tick.json`. The scenario of E14 is
`tools/mcrs_minecraft_probe/scenarios/block_set_properties.json`.

Set each block with `setblock` without `strict`, except where a step states `strict`. A `strict` set
calculates no side of the subject and sends no shape update to the neighbours. Read each property with
`execute if block <P> <block>[<property>=<value>]`. Write each result as one line of the fixture: the
subject, the step and the full state.

| Experiment | Steps |
|------------|-------|
| E1 | Set the subject at P. For each candidate of the fixture, section 1: set the candidate at P + E, record the state of the subject, remove the candidate, record the state again. Do it with `oak_fence`, `nether_brick_fence`, `glass_pane`, `iron_bars` and `cobblestone_wall` as the subject. |
| E2 | Set `oak_fence[north=true]` at P with no block at P + N. Set stone at P + S, record, remove it, record. Set `oak_fence` with all sides `true` and no neighbours; set stone at P + S and at P + U; record. |
| E3 | Set `oak_fence` at P and a gate, a trapdoor, stone at P + E. Open and close the gate and the trapdoor with `setblock`. Set the gate with `powered=true`. Replace the stone with `oak_leaves` and back. Record after each step. |
| E4 | Set an observer that looks at P, a lamp and a dropper that count its pulses. Set and remove stone, leaves and a gate at P + E; open the gate. Record the pulses. |
| E5 | Set `cobblestone_wall` at P with walls at no side, one side, two opposite sides, two sides that are not opposite, three sides and four sides. Record `up`. |
| E6 | With walls at `E` and `W`, at all four sides, and at `E` only: set each candidate of the fixture, section 4.3, at P + U. Record the sides and `up` before and after. |
| E7 | Set `oak_fence_gate` with `facing=north` and with `facing=east` at P. Set `cobblestone_wall`, then `oak_fence`, at each of the six neighbours in turn. Record `in_wall` after each set and after each removal. Set walls at both sides across the axis, remove them one by one. |
| E8 | Set `cobblestone_wall` at P with walls at `E` and `W`. At P + U, set a wall with walls at its sides `E` and `W` and a torch above it. Record the wall at P. |
| E9 | Set `shulker_box` at P + E and `oak_fence` at P. Open the box with the client. While the box is open, set `oak_fence`, `glass_pane`, `iron_bars` and `cobblestone_wall` at P in turn. Record each subject. |
| E10 | Do E1 with `oxidized_copper_bars` and `waxed_copper_bars` as the candidate and as the subject, and with `tuff_wall` as the subject. |
| E11 | Set air, stone, `cobblestone_wall`, `oak_fence` or `glass_pane` at P + E. Put the client in reach with yaw 180. Place the subject at P with the face up of the block at P + D. Record the subject and the block at P + E. Do it with `oak_fence`, `glass_pane`, `iron_bars`, `cobblestone_wall` and `oak_fence_gate`. |
| E12 | Set `cobblestone_wall` at P with walls at `E` and `W`. Change the block at P + U with a `strict` set. Then set a block at P + N, or remove the wall at P + E. Record the wall at P after each step. |
| E13 | Freeze the game with `tick freeze`. Check that the game is frozen before and after each sequence of requests. Set stone at P + E. Send a break of the stone and a placement of `oak_fence` at P without a pause. Use one client, then two clients, in both orders. Put `oak_fence` at P + W in these cases. Then put a torch or `snow[layers=8]` on the stone, and place the fence next to it. Then break the stone under `snow[layers=8]` and place a torch on the snow. Place a torch on stone and break the stone. Record the blocks and the item entities. |
| E14 | Set the neighbours of P without `strict`, or with `strict` where the case states it. Then set the subject at P with some properties listed. Use stone at `E` and `W`, walls at `E` and `W`, a wall at `E`, a fence at `E`, and no neighbour. Do it with `cobblestone_wall`, `oak_fence_gate`, `oak_fence` and `glass_pane`. Record each listed and each calculated property. |

The fixture holds the records of each experiment. Section I holds E3 with the powered gate, E6 with
`honey_block`, E8 and E10. Section J holds E9, E11 and E12. The traces of E13 and E14 hold their records.

## 9. Intentional deviations

None.
