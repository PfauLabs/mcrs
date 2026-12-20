# The `fill` command: behavioural specification

| Field | Value |
|-------|-------|
| Parser ids | `minecraft:block_pos` 1, `minecraft:block_state` 3 |

Version: see `assets/minecraft/version.json`. Source of the parser ids: `assets/mcrs/reports/registries.json`, registry
`minecraft:command_argument_type`.

This document states the forms of `fill` without a filter: the plain form and the modes
`replace`, `outline`, `hollow` and `strict`. It states the volume limit, the sets and the messages. It
does not prescribe an architecture.

## 0. Conventions

- **Node**, **source**, **error**: as `command-parser.md` defines them.
- **Region**: the box of block positions between the two corners, both corners included.
- **Border position**: a position of the region whose x, y or z is the smallest or the largest
  value of the region on that axis.
- **Inner position**: a position of the region that is not a border position.
- **Set**: one change of a block, as `block-simulation.md`, SIM-SET-002, states it.
- **Command state**: the block of CMD-FILL-003 for a position, with the properties that the
  command lists. Each property that the command does not list has its default value.
- **Adapted state**: the state that a set without `strict` writes at a position. It is the command
  state, with each property that the neighbours calculate (`block-connections.md`, CON-RUN-001, and
  `block-simulation.md`, the note "block changes by commands", step 1).
- Provenance labels: `registry.md`, section 0.3. ID prefix: `CMD-FILL`.

## 1. Scope

The modes `keep` and `destroy`, and the filter of `replace <filter>`, are out of scope.
CMD-FILL-001 shows them only to give the whole tree. Thus this document states `strict` only directly
after `<block>`.

---

### CMD-FILL-001: Tree

```
fill                                                   require command_level gamemasters
└── <from: minecraft:block_pos>
    └── <to: minecraft:block_pos>
        └── <block: minecraft:block_state>             executable
            ├── outline                                executable
            ├── hollow                                 executable
            ├── destroy                                executable
            ├── strict                                 executable
            ├── replace                                executable
            │   └── <filter: minecraft:block_predicate>   executable
            │       ├── outline                        executable
            │       ├── hollow                         executable
            │       ├── destroy                        executable
            │       └── strict                         executable
            └── keep                                   executable
```

The permission is PERM-LEVEL-001, level `gamemasters`. `argument-coordinates.md`, ARG-COORD-011,
states `block_pos`. `argument-block.md`, section 6, states `block_state`.

Provenance: `source_suggested`. Kind: wire. Confidence: high. Experiment: run `dumpReports`
(`tools/vanilla-oracle`), and compare the node `fill` in `commands.json` with the tree above.

### CMD-FILL-002: Corners and the volume limit

- **Behavior:**
  1. Resolve `from` and `to` with the loaded check of ARG-COORD-013. A corner in a column that is
     not loaded fails with `argument.pos.unloaded`. A corner outside the build height fails with
     `argument.pos.outofworld`.
  2. The region is the box with these corners. The order of the corners does not matter.
  3. Let `v` be the product of the three side lengths of the region, as a 64-bit integer. Let `n`
     be the value of the game rule `max_block_modifications`. The default of `n` is 32768.
  4. If `v` is more than `n`, fail with `commands.fill.toobig`, with `n` and `v`. The command
     changes no block.
- **Postconditions:** the command tests only the two corners. A column between them that is not
  loaded loads at once (`block-simulation.md`, the note "block changes by commands"). The command
  sets each position of the region in that column, as CMD-FILL-004 and CMD-FILL-007 state. Section
  4.2 (DEV-5) states a known defect of mcrs.

Provenance: `source_suggested`. Kind: semantic. Confidence: high. Experiment: run
`fill 0 -61 0 181 -61 181 minecraft:stone`. The region has 33124 positions. The reply is
`commands.fill.toobig` with 32768 and 33124.

### CMD-FILL-003: The block of each position

| Form | Border position | Inner position |
|------|-----------------|----------------|
| `fill <from> <to> <block>` | `block` | `block` |
| `... replace` | `block` | `block` |
| `... strict` | `block` | `block` |
| `... outline` | `block` | no change |
| `... hollow` | `block` | `air` |

`replace` without a filter is the same as the plain form.

A region with a side length of 1 has no inner position. Thus `outline` and `hollow` of a region
one block high set each position, as the plain form does. A ring of blocks needs four commands, one
for each side, or a region that is at least three blocks high.

Provenance: `source_suggested`. Kind: semantic. Confidence: high. Experiment: run
`fill 0 -60 0 4 -60 4 minecraft:oak_fence hollow`. All 25 positions hold a fence.

### CMD-FILL-004: The sets without `strict`

This rule applies to each form of CMD-FILL-003, except `strict`.

- **Behavior:**
  1. Visit each position of the region in order: x from the smallest value, then y, then z, with x
     the fastest.
  2. At each position, calculate the adapted state from the six neighbours as the world holds them
     at that time. A position that the command visited before holds the result of its set and of
     the shape updates after it. A position that the command did not visit yet holds its state
     from before the command, or the result of these shape updates.
  3. Set the adapted state with the flags 258 (`block-simulation.md`, SIM-SET-001). The set makes
     its shape updates at once, before the command visits the next position.
  4. After the set of the last position, run the follow-up of each counted position, in the order
     of the visits (`block-simulation.md`, the note "block changes by commands", step 3). The
     follow-up of a position P has these parts, in this order:
     1. When the set changed the block type at P, the removal side effect of the old state runs
        (`block-simulation.md`, SIM-SET-002, step 2.5).
     2. The neighbour updates around P, with the new block type as the source.
     3. When the new state has an analog output signal, the comparator output updates.
- **Postconditions:**
  - No neighbour update occurs between two sets of one command. A neighbour update from a position
    reads the states that the command wrote at all positions.
  - Each fence connects to the fences and the full blocks next to it, also to a fence of a later set.
  - The flags hold *sync-clients*, so each viewer of the column receives the change
    (SIM-SET-005).
  - The removal side effect of part 1 has an effect that a player sees with the blocks of the shipped
    data pack. For example, a `lever` with `face=floor` and `powered=true` is on stone at S, and a
    `redstone_lamp` with `lit=true` is at S + down. A `fill` with `air` over the lever updates the
    neighbours of S. The lamp gets no power, and it changes to `lit=false`. A container, such as a
    `chest`, updates the comparators that read it, also through a full block. Section 4.2 (DEV-3)
    states a known defect of mcrs. Part 1 of step 4 has the provenance `source_suggested`.

Observed (trace `tools/mcrs_minecraft_probe/traces/fill_adapt.json`, experiments F1 to F3):

- Two `oak_fence` with no connection stand next to each other on the x axis. A `fill` with
  `oak_fence` over both connects them and counts 1. The set at the first position changes its state.
  Its shape update connects the second fence, so the adapted state of the second position is the
  state that the position holds.
- Three `oak_fence` with no connection stand in a row. A `fill` with `oak_fence` over them connects
  all three and counts 1. The shape updates of the first set connect the second and the third fence.
- A `fill` with `oak_fence` over three positions of air connects the three fences and counts 3.
- A `redstone_block` is next to the second of two positions of air. A `fill` with `redstone_lamp`
  over them gives `lit=true` at the second position and `lit=false` at the first. The second lamp
  gets its only neighbour update from the follow-up of the first position, after the second set.

Provenance: `source_suggested_black_box_confirmed`. Kind: semantic. Confidence: high.

### CMD-FILL-005: Feedback and result

- **Behavior:**
  - If no position counts (CMD-FILL-006), fail with `commands.fill.failed`.
  - Else send `commands.fill.success`, with the count as an int primitive, as a success message
    with the broadcast flag set (`commands-packet.md`, CMDP-EXEC-004). The result is the count.
  - Section 4.2 (DEV-2) states a known defect of mcrs: the result is 0.

Observed (trace `tools/mcrs_minecraft_probe/traces/fill_adapt.json`, experiment F1): the first
`fill` over the two fences replies `commands.fill.success` with 1. The second replies
`commands.fill.failed`.

Provenance: `source_suggested_black_box_confirmed`. Kind: semantic; the keys and the argument order
are wire. Confidence: high.

### CMD-FILL-006: The count

- **Behavior:**
  1. A position counts when its set changes the state at the position. The command compares the
     state that it sets with the state that the position holds directly before the set.
  2. Without `strict`, the command compares the adapted state. It never compares the command state.
     Thus a position does not count when an earlier set of the same command already gave it the
     adapted state.
  3. A position also counts when the data of the command changes its block entity
     (`block-simulation.md`, the note "block changes by commands").
- **Edge cases:** the same command a second time counts no position when no other change occurs in
  between.

Observed (trace `tools/mcrs_minecraft_probe/traces/fill_adapt.json`, experiments F1 and F4): a
second `fill` with `oak_fence` over the two connected fences counts no position. A second `fill`
with the same `strict` state counts no position.

Provenance: `source_suggested_black_box_confirmed`. Kind: semantic. Confidence: high.

### CMD-FILL-007: The sets with `strict`

- **Behavior:**
  1. Visit each position of the region in the order of CMD-FILL-004.
  2. At each position, set the command state with the flags 818 (`block-simulation.md`,
     SIM-SET-001). The command calculates no property from the neighbours.
- **Postconditions:**
  - A listed property keeps its value. Each other property has its default value, also when a
    neighbour gives a connection.
  - The set makes no shape update, so no neighbour changes, also a neighbour that the command
    sets. The command runs no follow-up, so no neighbour update occurs.
  - The flags hold *sync-clients*, so each viewer of the column receives the change
    (SIM-SET-005).

Observed (trace `tools/mcrs_minecraft_probe/traces/fill_adapt.json`, experiment F4):

- A `fill` with `oak_fence` and `strict` over two positions of air counts 2. The two fences do not
  connect.
- A `fill` with `oak_fence[north=true]` and `strict` over a fence with `east=true` counts 1. The
  fence gets `east=false` and `north=true`. The fence at its east keeps `west=true`.

Provenance: `source_suggested_black_box_confirmed`. Kind: semantic. Confidence: high.

### CMD-FILL-008: A neighbour column that is not loaded

CMD-FILL-002 tests only the two corners. A position at a side of the region can have a neighbour in
a column that is not loaded. This rule applies to the sets without `strict`.

- **Behavior:**
  - The adapted state reads the block that the neighbour column holds after its load or its
    generation (`block-simulation.md`, SIM-SET-003). A shape update to that column changes the
    neighbour in the same way.
  - The command does not refuse the position, and it does not write the command state there
    instead of the adapted state. The command does not fail because of such a neighbour.
  - Section 4.2 (DEV-1) states a known defect of mcrs: the neighbour reads as air.

Observed (trace `tools/mcrs_minecraft_probe/traces/fill_adapt.json`, experiment F5): x = 9967 is not
loaded, and x = 9968 is loaded. A `fill` with `oak_fence` at x = 9968 and y = -61 counts 1. The
fence gets `west=true` from the `grass_block` of the column at x = 9967.

Provenance: `source_suggested_black_box_confirmed`. Kind: semantic. Confidence: high.

### CMD-FILL-009: The command completes before it returns

- **Behavior:** each set of the command, each shape update of these sets and each follow-up of
  CMD-FILL-004 occur before the command returns its result.
- **Postconditions:**
  - A later command reads the region after the command. This is also true of a later command of the
    same tick, for example the next line of a function.
  - A later break request or placement request reads the region after the command.
  - Section 4.2 (DEV-4) states a known defect of mcrs.

Provenance: `source_suggested`. Kind: semantic. Confidence: high. Experiment F6.

## 2. Unresolved

None.

## 3. Experiments

Use a vanilla server of the game version of `assets/minecraft/version.json`, on a new flat world.
The probe scenario `tools/mcrs_minecraft_probe/scenarios/fill_adapt.json` runs the experiments. It
joins one client and sends the commands to the console. Read each property with
`execute if block <P> <block>[<property>=<value>]`.

| Experiment | Steps | Rules |
|------------|-------|-------|
| F1 | Set `oak_fence` with `strict` at `0 -60 0` and at `1 -60 0`. Run `fill 0 -60 0 1 -60 0 minecraft:oak_fence` two times. Record the reply of each run and the sides of both fences after the first run. | CMD-FILL-004, CMD-FILL-005, CMD-FILL-006 |
| F2 | Set `oak_fence` with `strict` at x = 0, 1 and 2 of one row. Run `fill` with `oak_fence` over the row. Then run `fill` with `oak_fence` over a row of three positions of air. Record the replies and the sides of each fence. | CMD-FILL-004, CMD-FILL-006 |
| F3 | Set `redstone_block` at `2 -60 12`. Run `fill 0 -60 12 1 -60 12 minecraft:redstone_lamp`. Record `lit` of both lamps. | CMD-FILL-004 |
| F4 | Run `fill` with `oak_fence` and `strict` over two positions of air. Run `fill 0 -60 0 0 -60 0 minecraft:oak_fence[north=true] strict` two times over the connected fence of F1. Record the replies and the sides. | CMD-FILL-006, CMD-FILL-007 |
| F5 | Run `forceload add 10000 0`, and wait 3 seconds. Test the blocks at `9967 -61 0` and `9968 -61 0`. Run `fill 9968 -61 0 9968 -61 0 minecraft:oak_fence`. Record the reply and the sides of the fence. | CMD-FILL-008 |
| F6 | Add a data pack with the function `test:fill`. Its first line is `fill 0 -60 20 1 -60 20 minecraft:stone`, and its second line is `execute if block 1 -60 20 minecraft:stone run say filled`. Run `function test:fill`. Record the replies. | CMD-FILL-009 |

## 4. Intentional deviations

### 4.1 Deviations

None.

### 4.2 Known defects

The entries of this part are not deviations. Each entry states a known defect of mcrs. The rule states
the behaviour that mcrs must have, and the reference has this behaviour. A later change removes each
defect: each command runs to completion, with its sets, its shape updates and its follow-up, before
the next command or request starts. Each entry has the parts of a deviation entry, with these changes:

- **Defect** states what mcrs does. It replaces **Reason**.
- **Cases** states the inputs that show the defect.
- **Removal** states the condition that removes the defect.

**DEV-1.**

- **Rule**: CMD-FILL-008.
- **Reference**: the set loads or generates the neighbour column, and the adapted state reads its
  block. A shape update to that column changes the neighbour.
- **Defect**: a neighbour in a section that is not loaded reads as air. The command does not load
  the column. A shape update and a neighbour update to that position do not change the block there.
- **Cases**: a position at a side of the region has a neighbour in a column that is not loaded.
  - In experiment F5, the fence at x = 9968 gets `west=false`. The reference gives `west=true`.
  - Each block of `block-connections.md` at such a position, for example a pane, a wall or iron bars,
    connects to the neighbour as to air. A stair calculates its shape from air.
  - The count of CMD-FILL-006 can differ, because the adapted state differs.
  - When the column loads later, no shape update corrects the state.
- **Visible to the client**: yes, rarely. A column at a distance of 2 or less from the column of a
  player is loaded (`block-simulation.md`, SIM-TICK-005). Thus a region must touch the border of the
  loaded area.
- **Bug reference**: none.
- **Test**: a differential test runs no `fill` whose region has a neighbour in a column that is not
  loaded.
- **Removal**: the adapted state reads the neighbour column after its load or its generation, as
  CMD-FILL-008 states. A shape update to that column changes the neighbour.

**DEV-2.**

- **Rule**: CMD-FILL-005.
- **Reference**: the result of the command is the count. When no position counts, the command fails
  with `commands.fill.failed`, and it has no result.
- **Defect**: the command returns before its sets (DEV-4), so the count is not known when it returns.
  The command is a success with the result 0. The server sends the feedback later in the same tick,
  after the block simulation of the tick. The feedback is `commands.fill.success` with the count, or
  `commands.fill.failed`, as CMD-FILL-005 states.
- **Cases**:
  - `execute store result` stores 0, not the count.
  - `execute store success` stores 1, also when the feedback is `commands.fill.failed`.
  - Each other caller that reads the result or the success of the command, for example `return run`
    in a function, gets 0 and a success.
- **Visible to the client**: no. A player sees the same feedback. A data pack that stores the result
  sees a different value.
- **Bug reference**: none.
- **Test**: a differential test compares the feedback, and it does not compare the result or the
  success of `fill`.
- **Removal**: the command returns the count as its result. When no position counts, the command
  fails with `commands.fill.failed`.

**DEV-3.**

- **Rule**: CMD-FILL-004, step 4, part 1.
- **Reference**: when the set changed the block type at a position, the follow-up runs the removal
  side effect of the old state before the neighbour updates.
- **Defect**: the follow-up does not run the removal side effect. It runs only parts 2 and 3 of
  step 4.
- **Cases**: the old block has a removal side effect, and the new block has another type.
  - A `lever`, a button or a pressure plate with `powered=true` updates the neighbours of the block
    that it powers. Without these updates, the `redstone_lamp` of CMD-FILL-004 keeps `lit=true` until
    another update reaches it.
  - `redstone_wire` updates the neighbours of each neighbour. A redstone component at a distance of 2
    keeps its power until another update reaches it.
  - A container, such as a `chest`, a `barrel` or a `hopper`, does not update the comparators that
    read it through a full block. Such a comparator keeps its output.
  - The other blocks of the shipped data pack with a removal side effect act in the same way. These
    are the other blocks of redstone circuits, the other containers, rails, sculk sensors, a lightning
    rod, a jukebox, a lectern, a chiseled bookshelf, a shelf, a decorated pot, a copper golem statue, a
    piston head and a creaking heart.
- **Visible to the client**: yes. A redstone circuit next to the region can keep a state that the
  reference changes.
- **Bug reference**: none.
- **Test**: a differential test runs no `fill` without `strict` that replaces a block with a removal
  side effect by a block of another type.
- **Removal**: the follow-up runs part 1 of step 4, as CMD-FILL-004 states.

**DEV-4.**

- **Rule**: CMD-FILL-009.
- **Reference**: the sets, their shape updates and the follow-up occur before the command returns. A
  later command of the same tick reads the region after the command.
- **Defect**: the command gives its sets to the block simulation of the tick, and it returns before
  them. The sets, their shape updates and the follow-up occur later, in the block simulation of the
  tick.
- **Cases**: each case occurs in one tick.
  - A later command reads a block of the region. For example, a function runs `fill` and then
    `execute if block` at a position of the region. The reference tests the block that `fill` sets. mcrs
    tests the block from before the command.
  - Each other later command that reads a block of the region reads the block from before the command,
    for example `execute if blocks` or `data get block`.
  - The result of the command is 0 (DEV-2).
- **Visible to the client**: yes, rarely. A player sees the result of a later command, for example a
  message or a block that a command block chain or a function sets. The two commands must run in the
  same tick.
- **Bug reference**: none.
- **Test**: a differential test runs no command that reads the region of a `fill` in the same tick as
  that `fill`.
- **Removal**: the command makes its sets, their shape updates and the follow-up before it returns,
  as CMD-FILL-009 states.

**DEV-5.**

- **Rule**: CMD-FILL-002.
- **Reference**: the command tests only the two corners. A column of the region between them that is
  not loaded loads or generates at once, and the command sets each position of the region in it.
- **Defect**: the command does not load such a column, and it sets no position of the region in it.
  Each such position keeps its block.
- **Cases**: the two corners are in loaded columns, and the region crosses a column that is not loaded.
  - Run `forceload add 10000 0` and `forceload add 10240 0`. A column at a distance of 2 or less from
    a forced column is loaded. A `fill 10000 -61 0 10240 -61 0 minecraft:stone` sets no position in
    the ten columns from x = 10048 to x = 10207. These positions keep their blocks, also when these
    columns load later.
  - The count of CMD-FILL-006 does not include these positions. When no other position counts, the
    command fails with `commands.fill.failed`.
  - A set position next to such a column reads its neighbour as air (DEV-1).
- **Visible to the client**: yes, rarely. A column at a distance of 2 or less from the column of a
  player is loaded (`block-simulation.md`, SIM-TICK-005). Thus the region must be long, or its corners
  must be in columns that a ticket other than a player ticket loads.
- **Bug reference**: none.
- **Test**: a differential test runs no `fill` whose region crosses a column that is not loaded.
- **Removal**: the command sets each position of the region, also in a column that is not loaded
  before the command, as CMD-FILL-002 states.
