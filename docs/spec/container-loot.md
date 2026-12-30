# Container loot: behavioural specification

Version: see `assets/minecraft/version.json`.

This document states when a container with a saved loot table gets its contents. It states which
block entities and entities can hold a table and a seed, and their saved fields. It states each
event that rolls the table, and the events that do not. It states the context and the generator of
the roll, and when the table and the seed are cleared. It also states how world generation, a
template, a command and an item give a table and a seed to a container. It does not prescribe an
architecture.

Scope: the container source of a loot table. `loot.md` states the evaluation of a table
(LOOT-EVL), the key sets (LOOT-CTX-011) and the luck (LOOT-CTX-015). It also states the spread over
the slots (LOOT-CTR-001 to LOOT-CTR-005) and the random draws (LOOT-RND-002 and LOOT-RND-004 to
LOOT-RND-009). This document refers to these rules by id and does not state them again.

## 0. Conventions

### 0.1 Terms

- **Server**, **client**, **vanilla server**: as `login.md`, section 0.1, defines them.
- **Stack**, **empty stack**: as `item-stack.md`, section 0.1, defines them.
- **Loot table**, **table**, **context**, **parameter**, **key set**, **luck**, **generator**,
  **draw**, **drop list**, **free slot**, **keyed stream**: as `loot.md`, section 0.1, defines them.
- **Sequence stream**: as LOOT-RND-005 states it. **Exact mode** and **keyed mode**: as LOOT-RND-002
  states them.
- **Dimension random**: as `block-simulation.md`, section 0.1, defines it (SIM-RNG-001).
- **Spread**: the steps of LOOT-CTR-001 to LOOT-CTR-005.
- **Loot container**: a block entity or an entity of a type that CTL-HLD-001 lists.
- **Table reference**: the key of a loot table that a loot container holds. The save field is
  `LootTable`.
- **Seed**: the signed 64-bit integer that a loot container holds with its table reference. The
  save field is `LootTableSeed`. The seed 0 means "no seed" (LOOT-RND-004).
- **Unrolled container**: a loot container that holds a table reference.
- **Roll**: the steps of CTL-ROL-001 for one unrolled container.
- **Slot access**: an operation that reads the stack of a slot, or changes the stack of a slot, of
  a container. The save of a container is not a slot access.
- **Spectator**: a player in the game mode `spectator`.
- **Lock**: the item predicate in the save field `lock` of a block entity (component
  `minecraft:lock`). A player passes the lock when the main-hand item matches the predicate. A
  block entity without the field has no lock.
- **Double chest**: two blocks of the same chest type that the block state property `type`
  connects, with the values `left` and `right`. Each half is a separate loot container. The view of
  54 slots of a double chest has the 27 slots of the half `right` as the slots 0 to 26, and the 27
  slots of the half `left` as the slots 27 to 53.
- **64-bit draw**: one signed 64-bit value from the generator of a placement. For the 48-bit
  generator it is `next_long()` of BMR-PICK-003, step 4. For a Xoroshiro128++ generator it is the
  value `x` of LOOT-RND-006. A 64-bit draw is not a draw of an evaluation (LOOT-RND-006).

### 0.2 Provenance

The labels are those of `registry.md`, section 0.3. The author read the reference of the game
version above. Each rule states its kind, as `docs/spec/README.md` defines it.

### 0.3 Artefacts cited

- The data pack of the client jar: `data/minecraft/loot_table/chests/` (58 tables). Each of these
  tables has the type `chest` and a `random_sequence`.
- The structure templates of the client jar: `data/minecraft/structure/`. In these templates, 569
  block entity compounds have the field `LootTable`: 350 `chest`, 209 `barrel`, 6 `dispenser` and
  4 `decorated_pot`. No compound has the field `LootTableSeed`. No entity of a template has a
  table. 198 of these compounds also have the field `Items` with an empty list. They are all in the
  templates under `data/minecraft/structure/abandoned_camp/`. No compound with `LootTable` has an
  `Items` list with a stack, or the field `item`.
- The dispensers and the decorated pots with a table are all in the templates under
  `data/minecraft/structure/trial_chambers/`. The dispensers name the tables
  `dispensers/trial_chambers/corridor` and `dispensers/trial_chambers/chamber`. The pots name the
  table `pots/trial_chambers/corridor`. These tables have the type `chest`. Thus a template gives a
  table to a dispenser and to a decorated pot, and not only to a chest or a barrel.
- The data markers of CTL-GEN-005 in the same templates. The templates `shipwreck`, `igloo` and
  `end_city` have 44, 1 and 5 markers for a container. The block below each of them is a
  `minecraft:chest` with a compound and no `LootTable`. Each block of a type of CTL-HLD-001 in a
  vanilla template has a compound.
- `crates/rules/worldgen/mcrs_minecraft_worldgen_generator/tests/fixtures/template_placement.bin`:
  its census of the blocks with a block entity marks each block whose placement takes the draw of
  CTL-GEN-002. The 33 blocks have the 9 block entity types of CTL-HLD-001.
- `tools/vanilla-server/experiments/template-loot-draws/draws.jsonl`: the table and the seed of each
  container of 9 test templates, and of the structures of CTL-GEN-005 with test templates. A row has
  the number of 32-bit draws that the generator took before the seed. `draws.py` beside it is the
  procedure. The game placed the templates with `place template`, a structure block, `place
  structure` and the generation of a new world. The last rows are chunks of woodland mansions that a
  new world generated from the vanilla templates.
- `tools/vanilla-server/experiments/template-loot-draws/predicates.jsonl`: the seed that
  `append_loot` gives to each `minecraft:suspicious_sand` of 12 processor lists with random
  predicates, with the number of 32-bit draws before the seed. The game placed them with `place
  structure` and with the generation of a new world. `predicates.py` beside it is the procedure.
- `assets/mcrs/reports/registries.json`: the entries of `minecraft:block_entity_type`,
  `minecraft:entity_type` and `minecraft:trigger_type`.
- The loot fixture `crates/rules/inventory/mcrs_minecraft_loot_table_bake/tests/fixtures/vanilla/loot.bin` of the loot
  dumper of `tools/vanilla-oracle`, with `loot_capture_procedure.md` beside it.

### 0.4 ID prefixes

| Prefix | Subject |
|--------|---------|
| `CTL-HLD` | the loot containers, their saved fields and the item component |
| `CTL-TRG` | the events that roll the table, and the events that do not |
| `CTL-ROL` | the roll: its steps, its context, its generator and the clear of the reference |
| `CTL-GEN` | how world generation, a template, a command and an item assign a table and a seed |
| `CTL-DEV` | the intentional deviations of section 5.1 |

## 1. Loot containers

**CTL-HLD-001** (`source_suggested`, semantic, confidence medium). These block entity types and
entity types are loot containers. The type names come from `assets/mcrs/reports/registries.json`.
The slot count is the number of slots of the container for the spread (LOOT-CTR-002).

| Kind | Type | Slots |
|------|------|-------|
| block entity | `minecraft:chest` (also each copper chest), `minecraft:trapped_chest`, `minecraft:barrel`, `minecraft:shulker_box` | 27 |
| block entity | `minecraft:dispenser`, `minecraft:dropper`, `minecraft:crafter` | 9 |
| block entity | `minecraft:hopper` | 5 |
| block entity | `minecraft:decorated_pot` | 1 |
| entity | `minecraft:chest_minecart`, each `*_chest_boat`, `minecraft:bamboo_chest_raft` | 27 |
| entity | `minecraft:hopper_minecart` | 5 |

No other type is a loot container. The block entity `minecraft:brushable_block` has fields with the
same names, but it is not a loot container.

**CTL-HLD-002** (`source_suggested`, semantic, confidence medium). A loot container saves its table
reference and its seed in these fields of its compound:

| Field | Value | Written when |
|-------|-------|--------------|
| `LootTable` | an identifier: the key of a loot table | the container is an unrolled container |
| `LootTableSeed` | a long | the container is an unrolled container, and its seed is not 0 |

An unrolled container does not write its stacks: no `Items` field, and no `item` field for a
decorated pot. A loot container without a table reference writes no `LootTable` and no
`LootTableSeed`. It writes its stacks as a container without a table does. At the load:

- an absent `LootTableSeed` gives the seed 0;
- a compound with `LootTable` gives an unrolled container, and its slots are all empty;
- a compound with `LootTable` can also have an empty `Items` list, or no stack in `item`. The load
  accepts it, because it holds no stack. 198 compounds of the vanilla templates have this form
  (section 0.3);
- a compound with `LootTable` and an `Items` list with a stack, or a stack in `item`, fails the
  decode;
- a compound with `LootTableSeed` and without `LootTable` fails the decode;
- a compound without `LootTable` and without `LootTableSeed` gives a container without a table
  reference.

Each of the two failures is a separate error of the decode. Reason for the first failure: a
container holds a table reference with a seed, or the stacks, and never both. A load that accepts
both drops saved stacks with no report. Reason for the second failure: no event
reads a seed without a table reference. A load that accepts it drops saved data with no report,
because the next save does not write it. No vanilla template and no vanilla data pack file has
either form. CTL-DEV-002 records the reference.

A failure of the decode has this result for each carrier of the compound:

| Carrier | Result |
|---------|--------|
| a block entity of a saved chunk | the column loads. The compound is a kept entry: it gives no block entity, and the next save has it (`persistence.md`, SAVE-CHUNK-001) |
| a block entity of a template | the template loads, and each placement puts the block. The compound is a kept entry at the position of the block (CTL-GEN-004) |
| the compound of a command, for example `data merge`, `setblock`, `fill` or `summon` | the command fails with an error. No block and no entity changes |
| `minecraft:block_entity_data` of a stack (CTL-HLD-003, CTL-GEN-003) | the player places the block, and the block entity does not get the data of the component. The other components of the stack apply as PLC-INV-008 of `block-placing.md` states |

The key in `LootTable` does not need to name a table that exists (CTL-ROL-004). For a block
entity, the typed fields and the decode errors of this rule belong to `persistence.md`.

**CTL-HLD-003** (`source_suggested`, semantic, confidence medium). The item component
`minecraft:container_loot` holds a table reference and a seed. Its fields are `loot_table`, an
identifier, and `seed`, a long with the default 0. These events use it:

- The server places a block from a stack with the component. The block entity becomes an unrolled
  container with that table reference and seed. This does not apply to a decorated pot.
- The server makes a stack from an unrolled container of a block, and the stack gets the component.
  Two events do this. The first is a pick of the block with its data by a player in creative mode.
  The second is the drop of a shulker box that CTL-TRG-006 states. The 17 block tables of the
  shulker boxes copy the component with `copy_components` (`data/minecraft/loot_table/blocks/`).

The pick of an unrolled decorated pot with its data gives no `minecraft:container_loot`. The stack
gets `minecraft:block_entity_data` with `LootTable` and `LootTableSeed`. Thus a pot that a player
places from this stack is an unrolled container with the same table reference and seed.

A shulker box that an explosion breaks keeps its table reference and its seed in the item. A
shulker box that a player places from that item rolls the same table with the same seed. When the
seed is not 0, CTL-ROL-003 states when this roll gives the same stacks as the first box.

## 2. The events that roll the table

**CTL-TRG-001** (`source_suggested`, semantic, confidence medium). The server rolls the table of an
unrolled container at the first event of this section. The roll occurs in the same tick as the
event, before the event reads or changes a slot. Thus the event sees the stacks of the roll. Each
row of section 2 states whether the context has a player. A later event does not roll again,
because the roll cleared the table reference (CTL-ROL-005).

Exception (`design`, semantic): a roll can reach the search of an `exploration_map`
(LOOT-MOD-057). Then the roll is complete some ticks after the event, and the number of ticks is
unspecified (LOOT-MOD-060). Until the roll is complete, the container keeps its table reference and
its seed, and its slots hold no stack of the roll. Each event of this section in that time has no
effect on the slots, sees no stack and starts no second roll. For example:

- An open by a player (CTL-TRG-002) shows the container to the player when the roll is complete.
- A hopper, a dropper or a dispenser (CTL-TRG-008) moves no stack from or into the container.
- A comparator reads the signal of an empty container. It gets an update when the roll is complete.
- A removal of the block (CTL-TRG-005, CTL-TRG-006) removes the block at the event. The drop of
  that rule occurs at the block position when the roll is complete.
- A removal of an entity loot container (CTL-TRG-007) removes the entity at the event. The stacks
  drop at the position of the entity at the event when the roll is complete.

When the roll is complete, the server clears the table reference and the seed, and writes the
slots, in one step. Reason: the tick never waits for a search. CTL-DEV-004 records the reference.

**CTL-TRG-002** (`source_suggested`, semantic, confidence medium). A player opens an unrolled
container. The server rolls the table with that player (CTL-ROL-002), before it sends the contents
of the container to the client. Thus the first contents that the player sees are the stacks of the
roll. Exception: a roll that reaches a search shows the container when the roll is complete
(CTL-TRG-001). These actions open a container:

- a player uses a block loot container, and the block opens its menu;
- a player uses a chest minecart or a hopper minecart;
- a player uses a chest boat with the sneak key held, or a chest boat without a free seat;
- a passenger of a chest boat opens the inventory of the boat with the inventory key.

**CTL-TRG-003** (`source_suggested`, semantic, confidence medium). These conditions prevent the open
of CTL-TRG-002. Then the server does not roll the table, and the container stays an unrolled
container.

- The player is a spectator. A spectator can open a container without a table reference. A
  spectator gets no message and hears no sound for an unrolled container.
- The block loot container has a lock, and the player does not pass it. The player gets the action
  bar message `container.isLocked` with the name of the container, and the sound
  `minecraft:block.chest.locked`. A spectator passes each lock.
- The block does not open. For example, a block above a chest blocks its lid, a cat sits on the
  chest, or a block blocks the lid of a shulker box.

**CTL-TRG-004** (`source_suggested`, semantic, confidence medium). A player opens a double chest.
The server tests the conditions of CTL-TRG-003 for both halves before it rolls a table. When one
half fails, the server rolls no table. Otherwise it rolls the table of each unrolled half, with the
player. The half `right`, which holds the slots 0 to 26 of the view of 54 slots, rolls first. The
order changes a result only in exact mode, when both halves continue one sequence stream
(CTL-DEV-001).

**CTL-TRG-005** (`source_suggested`, semantic, confidence medium). The block of a block loot
container is removed, and the removal drops the contents of the container (BRK-DRP-002). The server
rolls the table without a player, also when a player breaks the block. Then the stacks of the roll
drop as the contents. This applies to each block loot container except a shulker box (CTL-TRG-006).
These removals drop the contents:

- a break by a player, in survival mode and in creative mode;
- an explosion;
- the command `setblock` with the mode `destroy`, and `fill` with the mode `destroy`;
- each other removal of the block that is not in CTL-TRG-010.

The game rule `block_drops` does not change the roll (BRK-LOOT-005). A decorated pot that a
projectile breaks also rolls its table.

**CTL-TRG-006** (`source_suggested`, semantic, confidence medium). The break of an unrolled shulker
box has these results:

| Break | Roll | The shulker box item |
|-------|------|----------------------|
| a player in survival or adventure mode | with that player | holds the stacks of the roll in `minecraft:container`, and has no `minecraft:container_loot` |
| a player in creative mode | without a player | drops only when the roll gave a stack. It holds the stacks of the roll |
| an explosion, a piston, or another break without a player | no roll | holds `minecraft:container_loot` with the table reference and the seed (CTL-HLD-003) |

**CTL-TRG-007** (`source_suggested`, semantic, confidence medium). An entity loot container is
removed for one of these reasons. The server rolls the table without a player, and the stacks of the
roll drop as the contents of the entity.

- Damage destroys the entity. The game rule `entity_drops` does not change the roll, and the
  contents drop also when the game rule is false.
- A player in creative mode hits the entity.
- The command `kill` kills the entity.

The unload of the entity with its chunk, and a change of dimension, do not roll the table. The
entity keeps its table reference and its seed.

**CTL-TRG-008** (`source_suggested`, semantic, confidence medium). These mechanisms make a slot
access without a player. Each one rolls the table of an unrolled container without a player. The
column "Moment" states the event in the tick at which the mechanism reads the slots.

| Mechanism | When it rolls | Moment |
|-----------|---------------|--------|
| a hopper or a hopper minecart under the container | the hopper has room for a stack, and it tries to take a stack from the container | the transfer of the hopper |
| a hopper that points into the container | the hopper holds a stack, and it tries to put the stack into the container | the transfer of the hopper |
| a dropper that points into the container | the dropper puts a stack into the container | the dispense of the dropper |
| an unrolled hopper | its next transfer attempt: the hopper is enabled, and it has no cooldown | the transfer of the hopper |
| a dispenser or a dropper | redstone activates it. It rolls before it selects a slot | the scheduled tick of the dispense, 4 ticks after the activation |
| a crafter | redstone activates it. It rolls before it reads its slots | the scheduled tick of the craft, 4 ticks after the activation |
| a comparator | the comparator reads the container. It reads a minecart container through a detector rail that the minecart is on. A comparator reads 0 from a chest with a blocked lid (CTL-TRG-003), and does not roll it | each time the comparator calculates its input: at a neighbour update of the comparator, in its scheduled tick, when an entity places it, and when a player changes its mode |
| a copper golem | the golem tests the slots of a chest, or changes them | the tick of the golem in which it comes within its interaction range of the chest |
| a decorated pot | a player uses the pot, with an item or with an empty hand. The pot rolls before it tests the item. A use with the sneak key held and an item in a hand does not roll | the use of the block by the player |

The transfer of a hopper occurs in the tick of its block entity. A hopper, a comparator and a
copper golem see a double chest as the view of 54 slots. An access to a slot rolls only the half that
holds that slot. A comparator reads each slot in ascending order, so it rolls the half `right`
first. A copper golem tests the half `right` first, and it tests the half `left` only when the half
`right` is empty after its roll.

The row of a crafter is `design`, semantic. Reason: without the roll, a crafter that holds a table
crafts from its empty slots, and a later open replaces these slots with the stacks of the roll.
CTL-DEV-003 records the reference for a crafter.

**CTL-TRG-009** (`source_suggested`, semantic, confidence medium). These commands make a slot access
without a player. Each one rolls the table of an unrolled container without a player, also when the
command source is a player.

- `loot insert`, `loot replace block` and `loot replace entity` into the container;
- `item replace block`, `item replace entity` and `item modify` on a slot of the container;
- `execute if items` and `execute unless items` on a slot of the container.

When the roll of the container reaches a search, each of these commands sees the container as the
exception of CTL-TRG-001 states. A table that `loot` names, and a modifier that `item modify` names,
are separate evaluations. LOOT-MOD-060 states which of them waits for its own search.

**CTL-TRG-010** (`source_suggested`, semantic, confidence medium). These events do not roll the
table. The container keeps its table reference and its seed.

- The save of a chunk or of an entity, and the unload of a chunk.
- `data get block` and `data get entity`. The result shows `LootTable` and no `Items`.
- `clone`. The copy is an unrolled container with the same table reference and seed. The block of
  the mode `move` is removed without a drop.
- `setblock` with the mode `replace` or `strict`, and `fill` with each mode except `destroy`. These
  remove the block without a drop of the contents.
- The pick of a block with its data (CTL-HLD-003).
- A refused open (CTL-TRG-003).

## 3. The roll

**CTL-ROL-001** (`source_suggested`, semantic, confidence medium). A roll of an unrolled container
does these steps:

1. Clear the table reference (CTL-ROL-005).
2. Make the context of CTL-ROL-002 with the key set `minecraft:chest` (LOOT-CTX-011).
3. Evaluate the table of the reference with that context (LOOT-EVL-001) and the generator of
   CTL-ROL-003 or CTL-ROL-007.
4. Spread the drop list over the slots of this loot container (LOOT-CTR-001), with the same
   generator.

The spread puts stacks only in the free slots (LOOT-CTR-001). A stack that does not fit is lost
(LOOT-CTR-004). Each half of a double chest is a container of 27 slots for the spread. A slot
access of the steps 3 and 4 does not roll again, because step 1 cleared the reference. Step 1 also
clears the reference when the table does not exist (CTL-ROL-004) or gives an empty drop list.

Exception: a roll that reaches a search (LOOT-MOD-057) clears the table reference and the seed when
the roll is complete. The server writes the slots of step 4 in the same step (CTL-TRG-001). The
result of steps 3 and 4 is the result that LOOT-MOD-058 states for the generator at the event.

**CTL-ROL-002** (`source_suggested`, semantic, confidence medium). The context of a roll holds
these values and no other parameter:

| Value | Block loot container | Entity loot container |
|-------|----------------------|-----------------------|
| `origin` | the centre of the block position: `(x + 0.5, y + 0.5, z + 0.5)` | the position of the entity at the event of the roll |
| `this_entity` | the player of the event, when the event has one | the same |
| luck | the luck of that player (LOOT-CTX-015); 0 without a player | the same |

The origin decides a condition `location_check` and the search of an `exploration_map`, for example
in `chests/abandoned_mineshaft` and `chests/shipwreck_map`. No vanilla table of the type `chest`
reads `this_entity`, and no such table uses `quality` or `bonus_rolls`.

**CTL-ROL-003** (`source_suggested_black_box_confirmed`, semantic, confidence high). A roll of a
container with a seed that is not 0 takes its draws from the generator that LOOT-RND-004 selects
for that seed. The evaluation and the spread take all their draws from this one generator
(LOOT-RND-008). Two containers in the same world can have the same table, the same seed, the same
origin, the same luck and the same free slots. Then they get the same stacks in the same slots.

**CTL-ROL-004** (`source_suggested`, semantic, confidence medium). The table reference can name a
key that the registry `minecraft:loot_table` does not hold. Then the roll clears the reference and
puts no stack in a slot. The server does not report an error. A table of a type other than `chest`
uses the context of CTL-ROL-002 all the same (LOOT-CTX-012).

**CTL-ROL-005** (`source_suggested`, semantic, confidence medium). After a roll, the container has no
table reference and the seed 0. Thus:

- the next save writes the stacks, and writes no `LootTable` and no `LootTableSeed`;
- a container rolls its table at most one time for each table reference that it gets;
- a later assignment of a table without a seed (CTL-GEN-003) gives the seed 0, and not the seed of
  the earlier table.

**CTL-ROL-006** (`design`, semantic). A roll with a seed that is not 0 is in the exact mode of
LOOT-RND-002. A parity test makes a loot container with the slot count of a fill case of the
loot fixture, all slots empty. It gives the container the table reference and the seed of
the case, and the origin of the case. Then it rolls with no player. It compares the stack of each
slot and the state of the generator after the spread with the case.

**CTL-ROL-007** (`design`, semantic). A roll of a container with the seed 0 takes its draws from a
keyed stream (LOOT-RND-009). This is the keyed mode of LOOT-RND-002. The value of the key that
tells the source apart (LOOT-RND-009, fourth item) is:

- for a block loot container: the key of the dimension and the block position;
- for an entity loot container: the UUID of the entity.

Thus the two halves of a double chest roll from two separate streams, and the order of their rolls
does not change a result. Two containers with the seed 0 and the same table get independent stacks.
The evaluation and the spread take their draws from the same keyed stream. A parity test compares
the distribution of the stacks over many rolls. CTL-DEV-001 records the reference behaviour.

## 4. The assignment of a table and a seed

**CTL-GEN-001** (`source_suggested`, semantic, confidence medium). A world generation feature or a
structure piece can put a loot container with a table. It then takes one 64-bit draw from its own
generator, and the draw becomes the seed. The container stays an unrolled container until an event
of section 2. These vanilla sources do this:

| Source | Container | Table |
|--------|-----------|-------|
| the feature `monster_room` | chest | `chests/simple_dungeon` |
| the bonus chest of a new world | chest | `chests/spawn_bonus_chest` |
| a structure piece that places a chest, for example a desert pyramid, a jungle temple, a nether fortress, a stronghold, a woodland mansion, a buried treasure, an igloo, an ocean ruin, a shipwreck or an end city | chest | the table of the piece |
| a jungle temple | dispenser | `chests/jungle_temple_dispenser` |
| a mineshaft corridor | chest minecart | `chests/abandoned_mineshaft` |

The generator of each source, the order of its draws and the positions belong to the documents of
the structures and the features. Thus the seed of each container depends on the world
seed and on the position of the structure. For a container of a data marker, CTL-GEN-005 states the
draw and its order.

**CTL-GEN-002** (`source_suggested_black_box_confirmed`, `draws.jsonl` of section 0.3, semantic,
confidence high). The placement of a template puts its blocks in this order:

1. the blocks without a compound that have a full collision shape;
2. the other blocks without a compound;
3. the blocks with a compound.

In each group, the order is ascending by `y`, then by `x`, then by `z`, in the coordinates of the
template before the rotation and the mirror. The block and the compound of the template select the
group. A processor does not change the group or the order.

The block entity of a block with a compound can be a loot container. For each such block that the
placement puts, the placement takes one 64-bit draw from its generator. Here the block and the
compound are those after the processors. In a compound with `LootTable`, the draw replaces the field
`LootTableSeed`. Then the block entity loads the compound (CTL-HLD-002, CTL-GEN-004).

Example: a template has a chest with a compound at `y` 0 and a stone with no compound at `y` 1. A
processor changes the stone to a barrel, and its modifier gives the barrel a compound. The barrel is
in the group 1. Thus it takes the first draw, and the chest takes the second draw.

The draw applies to each of the 9 block entity types of CTL-HLD-001, and to no other type. The block
that the placement puts gives the type. This is the block after the processors, and not the block of
the template. Thus:

- a compound with `LootTable` gives an unrolled container with the table of the compound and a new
  seed. The vanilla templates give tables to chests, barrels, dispensers and decorated pots
  (section 0.3);
- a compound without `LootTable` gives no table, but it still takes its draw. That draw changes
  the seeds of the later containers of the placement;
- a compound that does not decode also takes its draw, and so does a compound with no keys;
- a block that the placement does not put takes no draw. Such a block is outside the bounding box
  of the placement, or outside the build height, or a processor removes it;
- a block of a loot container with no compound after the processors takes no draw of this rule;
- a `minecraft:brushable_block` takes no draw, also when its compound has `LootTable`;
- when a processor changes the block, the new block decides. A trapped chest with `LootTable` that
  becomes a barrel gives a barrel with that table, and it takes a draw. A furnace that becomes a
  chest also takes a draw. A barrel that becomes a furnace gets no table and takes no draw.

The placement takes the draws in the order of the blocks. These parts of a placement have a fixed
relation to the draws:

- **Processors:** a processor takes no draw from the generator of the placement. This applies also
  to a processor or a predicate with a probability, to `capped`, and to the processors that a
  `minecraft:ruined_portal` and a `minecraft:ocean_ruin` add.
- **Modifier `append_loot`:** it takes no draw from the generator of the placement. A loot container
  with this modifier always has a compound, and thus takes its draw of this rule. CTL-GEN-006 states
  the table and the seed.
- **Modifier `clear`:** the compound then has no keys, and the block still takes its draw.
- **Water and entities:** the water of a block and the entities of the template take no draw from
  the generator of the placement.
- **Data markers:** CTL-GEN-005 states their draws, which come after all draws of this rule.

The generator of the placement is as follows:

| Placement | Generator |
|-----------|-----------|
| the load mode of a structure block, with the field `seed` not 0 | a new 48-bit generator (BMR-PICK-003), set to `seed` |
| `place template`, with the argument `seed` not 0 | a new 48-bit generator, set to `seed` |
| a structure block or `place template` with the seed 0 | a new 48-bit generator, set to a seed that the server selects for each placement |
| a structure in world generation | the generator that `docs/structures.md`, M5, states |
| `place structure` | the dimension random. Its state at the start of the placement is unspecified |

A structure that crosses more than one chunk is one placement for each chunk.

The method that selects the seed for the seed 0 is unspecified, and a parity test does not compare
it. The argument `seed` of `place template` is a 32-bit int with the default 0 (`source_suggested`).
With an integrity below 1, the structure block and `place template` remove blocks with a second
generator of the same seed. That generator takes no 64-bit draw of this rule. A block that the
integrity removes takes no draw. A template keeps the fields `LootTable` and `LootTableSeed` of an
unrolled container when a structure block saves it.

**CTL-GEN-003** (`source_suggested`, semantic, confidence medium). These commands and items give a
table reference and a seed directly, with the fields of CTL-HLD-002:

- `setblock`, `fill` and `summon` with a compound that has `LootTable`;
- `data merge` and `data modify` on a loot container;
- a stack with `minecraft:container_loot` (CTL-HLD-003), or with `minecraft:block_entity_data` that
  has `LootTable`.

A compound with `LootTable` and without `LootTableSeed` gives the seed 0. Thus each chest that
`setblock` places with only `LootTable` rolls from a keyed stream (CTL-ROL-007).

**CTL-GEN-004** (`black_box_confirmed` for the type, the file with no template, the jigsaw block and
the structure block, also for the type after a processor (`draws.jsonl` of section 0.3), `design`
for the kept entry and the rows of CTL-DEV-005, semantic, confidence high). A template can come from
a data pack, and its compounds can hold each NBT value. A block can also have no compound. Neither a
compound nor its absence fails the template or stops the start of the server.

- **Type:** the block that the placement puts gives the block entity type. The fields `id`, `x`, `y`
  and `z` of the compound have no effect. Thus a compound with no `id`, with an unknown `id`, or
  with the `id` of another type loads as each other compound of that block. This applies also to a
  block that a processor changed: the save has the `id` of the type of the new block.
- **Block with no block entity:** the compound has no effect.
- **Kept entry:** the server puts the block, and the compound is a kept entry in the cases 5 and 6
  of `persistence.md`, SAVE-CHUNK-001. The kept entry has the `id` of the type and the position of
  the placed block. Each other key is as in the template, with the seed of CTL-GEN-002. The stacks
  that CTL-GEN-006 removes make no kept entry.
- **Invalid value of a sent key:** the block gets its block entity, as SAVE-CHUNK-001 states.
- **Jigsaw block:** a structure replaces a `minecraft:jigsaw` of its template by the block state of
  `final_state`. For a template of a pool element, the table below gives the result. A fixed type is a
  structure type that names its templates itself, for example `minecraft:igloo`. For a template of a
  fixed type, `worldgen-jigsaw.md`, JIG-GEN-002, gives the result.
- **Other keys of a jigsaw block:** a value of `name`, `target`, `pool`, `joint`,
  `placement_priority` or `selection_priority` that is not valid gives the default of
  `block-entity-sync.md`, BES-KEY-003. The structure then uses the jigsaw block with that default.
- **Structure block:** a structure does not place a `minecraft:structure_block`. The world keeps its
  block. A compound with the `mode` `"DATA"` is a data marker of the structure. A structure block
  with no compound, with no `mode`, or with a `mode` that is not a name of BES-KEY-003 is no data
  marker, and it has no other effect.
- **`place template`:** this command replaces no jigsaw block and no structure block. It places each
  of them with the data of its compound. `final_state` stays as it is, also when it gives no block
  state. A block with no compound gets the data of a block with no load (BES-KEY-003).
- **Log:** when the server reads the template, it logs one warning for each of these:
  - a compound of case 5;
  - an invalid value of a sent key;
  - a `final_state` that gives no block state;
  - a jigsaw block with no compound.

  The warning has the key of the template, the type, the position in the template and the error.
- **File with no template:** when the server cannot read the file, it logs an error with the key.
  The template then does not exist.
  - `place template` fails with `commands.place.template.invalid`. The load mode of a structure block
    shows `structure_block.load_not_found`.
  - An element of a template pool that names it places nothing. The structure keeps its other pieces,
    and the server starts.
  - A structure type can name a template itself, and not through a pool. `docs/structures.md`, T6,
    gives the result for such a template.

| Jigsaw block of a pool element | Result |
|--------------------------------|--------|
| `final_state` gives a block state | that block state, with no compound |
| `final_state` is `minecraft:structure_void` | no block; the world keeps its block |
| no `final_state`, or a tag that is not a String | `minecraft:air` |
| `final_state` gives no block state | no block; the world keeps its block |
| no compound | the jigsaw block stays; it is not in the list of `docs/structures.md`, J4 (CTL-DEV-005) |

A `final_state` gives no block state in these cases: the empty string, an invalid name, an unknown
block, an unknown property and an invalid value of a property. A compound after the block state has
no effect.

Reason for one rule: a compound that does not decode has the same result in a template and in a saved
chunk. The owner of the data finds the value in the log and in the save, and the world loads.
SAVE-DEV-022 records the reference. Evidence: `record.jsonl` and, for a jigsaw block and a structure
block, `jigsaw.jsonl` in `tools/vanilla-server/experiments/block-entity-invalid/`.

**CTL-GEN-005** (`source_suggested_black_box_confirmed`, `draws.jsonl` of section 0.3, semantic,
confidence high). The observers are a player and a data pack, through the stacks of the containers.
In world generation, a structure of a fixed type (CTL-GEN-004) places its template. Then it reads
the data markers in its bounding box, in the order of group 3 of CTL-GEN-002. The text of a marker
is its field `metadata`. A marker for a container has one of these forms. The comparison of the text
is exact and does not ignore case.

| Structure type | Text of the marker | Position of the container | Types that get the table | Table |
|----------------|--------------------|---------------------------|--------------------------|-------|
| `minecraft:shipwreck` | is `map_chest`, `treasure_chest` or `supply_chest` | the block below the marker | each block entity type of CTL-HLD-001 | `chests/shipwreck_map`, `chests/shipwreck_treasure` or `chests/shipwreck_supply` |
| `minecraft:end_city` | starts with `Chest` | the block below the marker | each block entity type of CTL-HLD-001 | `chests/end_city_treasure` |
| `minecraft:igloo` | is `chest` | the block below the marker | only `minecraft:chest` and `minecraft:trapped_chest` | `chests/igloo_chest` |
| `minecraft:ocean_ruin` | is `chest` | the position of the marker, where the structure puts a `minecraft:chest` | that chest | `chests/underwater_ruin_big` for a large ruin, `chests/underwater_ruin_small` for a small ruin |
| `minecraft:woodland_mansion` | starts with `Chest` | the position of the marker, where the structure puts a `minecraft:chest` | that chest | `chests/woodland_mansion` |

- **Draw:** the structure takes one 64-bit draw for each container that gets a table. The draw comes
  from the generator of the placement, and it becomes the seed. It comes after all draws of
  CTL-GEN-002 for the template, and before the next marker.
- **Second draw:** a container of the template with a compound already took a draw of CTL-GEN-002.
  The marker takes one more draw. CTL-GEN-006 states what the container has after the marker.
- **Compound of the container:** the container gets the table and takes the draw of the marker for
  each compound. The compound can have no `LootTable`, or it can be a compound that does not decode.
  The template can also have no compound for the container.
- **No draw:** a marker takes no draw in these cases:
  - its text has no row in the table;
  - the block below it has no block entity, or a block entity of a type that does not get the table.
    Example: a `minecraft:barrel` below the marker of an igloo gets no table and takes no draw;
  - the position of a marker of a woodland mansion already holds the block `minecraft:chest`.
- **Entities:** in world generation, each of these markers makes entities and takes no draw from the
  generator of the placement: `drowned` of an ocean ruin, `Mage`, `Warrior` and `Group of Allays` of
  a woodland mansion, and `Sentry` and `Elytra` of an end city. The number of the allays and the
  setup of each entity come from a different generator. Thus such a marker does not change the seed
  of a later container.
- **`place structure`:** here the generator of the placement is the dimension random (CTL-GEN-002),
  and the setup of a mob takes its draws from the same generator. Thus `drowned`, `Mage`, `Warrior`
  and `Group of Allays` change the seeds of the later containers. `Sentry` and `Elytra` do not
  change them. The number of the draws of a mob is unspecified. A seed that comes after such a
  marker with `place structure` is no evidence for world generation.
- **Other structures:** a data marker in a template of a pool element, of a `minecraft:ruined_portal`
  or of a `minecraft:nether_fossil` has no effect and takes no draw.

Each draw changes the later draws of the same generator, and thus the seeds of the later containers.
In the vanilla templates, each marker of the first three rows is above a `minecraft:chest` (section
0.3). Only a data pack thus shows the difference between their types.

**CTL-GEN-006** (`source_suggested_black_box_confirmed`, `draws.jsonl` of section 0.3,
`black_box_confirmed` for the generator of a rule processor, `predicates.jsonl` of section 0.3,
`design` for the bullets Kept entry and Other block, semantic, confidence high). The observers are a
player and a data pack, through the contents of the block. The modifier `append_loot` of a processor and a marker
of CTL-GEN-005 each give a table to a placed block. `append_loot` applies to a loot container and to
a `minecraft:brushable_block`. The block gets the table before the server decodes its compound.

- **Table:** the table replaces the field `LootTable` of the compound.
- **Seed:** a new seed replaces the field `LootTableSeed`. For a loot container, it is the 64-bit
  draw of CTL-GEN-002 or of CTL-GEN-005. For a `minecraft:brushable_block`, it is the next 64-bit
  draw of the generator of the rule processor, after the draws of the predicates.
- **Stacks:** the field `Items` or `item` of the compound is removed. The stacks are not in the
  world and not in the save.
- **No compound:** the block gets a compound with only the table and the seed.
- **Kept entry:** each other key of the compound stays. When one of them has a value of the case 5
  of `persistence.md`, SAVE-CHUNK-001, the compound is a kept entry. It has the new table and the
  new seed. The number of draws does not change.
- **Other block:** `append_loot` gives no table to a block entity of another type. That block keeps
  its stacks.

Reason: the data pack asks for the table in place of the contents. The template still has the
stacks, so the save loses no data.

**Generator of a rule processor.** For each block, each processor `minecraft:rule` makes one new
48-bit generator (BMR-PICK-003). Its seed is the position seed of the block in the world
(`block-model-resolution.md`, BMR-PICK-001). A `minecraft:rule` that is the delegate of a
`minecraft:capped` does the same. The predicates of all rules of that processor and the modifier use
this one generator, in this order:

1. The processor tests the rules in the order of the list.
2. In a rule, it tests `input_predicate`, then `location_predicate`, then `position_predicate`. When
   one of them fails, the rule fails, and the later predicates of that rule take no draw.
3. The first rule that passes gives the block. Its `append_loot` then takes the 64-bit draw. The
   processor tests no later rule.

These predicates take one 32-bit draw for each test. The draw stays taken when the rule fails.

- `minecraft:random_block_match` and `minecraft:random_blockstate_match` take it only when the block
  matches. For a different block, they take no draw.
- `minecraft:axis_aligned_linear_pos` takes it for each test.

`minecraft:block_match` and `minecraft:always_true` take no draw. The draws of one processor do not
change the generator of the next processor.

Examples, for a block that gets `minecraft:suspicious_sand` with `append_loot`:

| Rules of the processor | 32-bit draws before the seed |
|------------------------|------------------------------|
| the matching rule has `block_match` | 0 |
| the matching rule has `random_block_match` | 1 |
| a rule with `random_block_match` for the block fails, then `block_match` passes | 1 |
| a rule with `random_block_match` for a different block fails, then `block_match` passes | 0 |
| two rules with `random_block_match` for the block fail, then a third one passes | 3 |
| a rule with a random `input_predicate` that passes and a random `location_predicate` that fails, then `block_match` passes | 2 |
| a `random_block_match` fails in an earlier processor, then `block_match` passes in this one | 0 |

## 5. Intentional deviations, unresolved items

### 5.1 Intentional deviations

**CTL-DEV-001.**

- **Rule**: CTL-ROL-007.
- **Reference**: a roll with the seed 0 continues the sequence stream of the `random_sequence` of
  the table (LOOT-RND-005). Each vanilla table of the type `chest` has a `random_sequence`. A table
  without one takes the dimension random (SIM-RNG-001). Thus the stacks depend on
  the order of all earlier rolls of the same sequence. Both halves of a double chest continue one
  stream, and the half `right` rolls first. LOOT-DEV-101 records the same difference for each
  source.
- **Visible to the client**: no, as a distribution. A player cannot repeat the stacks of the
  vanilla server for a container with the seed 0. The containers of world generation have a seed,
  and this deviation does not change them.
- **Test**: a differential test of a container with the seed 0 compares the distribution of the
  stacks over many rolls. A test in exact mode gives the state of the sequence stream as the
  generator.

**CTL-DEV-002.**

- **Rule**: CTL-HLD-002.
- **Reference**: the load ignores the stacks of a compound with `LootTable` and a non-empty `Items`
  list or a stack in `item`. The container rolls its table, and the stacks are lost. The load also
  ignores `LootTableSeed` without `LootTable`, and the next save does not write it. The vanilla
  server never writes either form. It logs nothing for either form. The result is the same in a saved
  chunk and in a template
  (`tools/vanilla-server/experiments/block-entity-invalid/record.jsonl`).
- **Visible to the client**: yes, only through a command, a custom template, a custom stack or a save
  that a tool changed. A `data merge`, `setblock`, `fill` or `summon` with such a compound gives an
  error in place of a container. In a template and in a saved chunk, the block has no block entity
  (CTL-HLD-002). A block that gets its table from CTL-GEN-006 has no difference.
- **Test**: a differential test does not use such a compound.

**CTL-DEV-003.**

- **Rule**: CTL-TRG-008, the row of a crafter.
- **Reference**: the craft of a crafter reads its slots, but it does not roll the table first. An
  unrolled crafter thus crafts nothing, and it keeps its table reference and its seed.
- **Visible to the client**: yes, only for a crafter that gets a table from a command or an item.
  No vanilla source gives a table to a crafter. The player sees a craft from the stacks of the roll.
- **Test**: a differential test does not activate an unrolled crafter.

**CTL-DEV-004.**

- **Rule**: CTL-TRG-001, the exception, and CTL-ROL-001.
- **Reference**: a roll that reaches a search runs the search in the tick of the event. The event
  sees the stacks of the roll in that tick, and the tick takes as long as the search.
- **Visible to the client**: yes. A container whose table has `exploration_map`, for example
  `chests/shipwreck_map`, shows its contents some ticks after the open. A hopper, a comparator or a
  drop of the break gets the stacks some ticks after the event.
- **Test**: a differential test compares the slots and the stacks after the roll is complete. It
  does not compare the tick of the stacks.

**CTL-DEV-005.**

- **Rule**: CTL-GEN-004, a jigsaw block with no compound, and a structure block with no valid
  `mode`.
- **Reference**: the assembly of a jigsaw structure fails for a jigsaw block with no compound. The
  placement of a structure fails for a structure block whose compound has no valid `mode`. In both
  cases `place structure` fails with an unexpected error, and the generation of the column fails. A
  new world that has such a structure near its spawn never completes its start. For a structure
  block with no compound, the reference agrees with the rule. For a `final_state` that gives no
  block state, it logs an error at each placement, and not one warning at the read of the template.
- **Reason**: one block of a data pack must not stop the server. A jigsaw block with no compound
  stays, as in a fixed type.
- **Visible to the client**: yes, only for a data pack with such a template. The player sees a
  structure where the vanilla server has no column.
- **Test**: a differential test does not use such a template.

### 5.2 Unresolved

None.

Item U1 is closed: CTL-ROL-007 applies the decision of LOOT-RND-009 to a container with the seed 0.
Item U2 is closed: CTL-TRG-005 and CTL-TRG-006 state the context of a break. A roll from a saved
seed must give the stacks of the vanilla server, also for a player with a luck other than 0. Item
U4 is closed: CTL-TRG-008 rolls the table of a crafter at its activation (CTL-DEV-003). Item U3 is
closed: CTL-HLD-002 states the load of each form, with CTL-DEV-002.
