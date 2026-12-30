# RFD 90: The block decides its block entity

- Authors: andreypfau
- State: discussion
- Labels: data, engine, worldgen

This RFD states what decides the type of a block entity. Read it before you load, place or remove a
block entity. The rules are SAVE-CHUNK-001 of [`persistence.md`](../spec/persistence.md), and
CTL-GEN-002, 004, 005 and 006 of [`container-loot.md`](../spec/container-loot.md). This RFD holds
the reasons.

## Problem

The block at a position and the `id` of a compound can name different block entity types. A template
of a data pack and an edited save can both do this. The table of block states held only the flag
`HAS_BLOCK_ENTITY`. The code thus knew that a block has a block entity, but not its type.

## Decision

The block at a position decides the type of its block entity.

1. **The block state holds the type.** `BlockStateData` has the field `block_entity`, an
   `Option<BlockEntityType>`. The generated block definitions give the value. The flag is removed,
   because it states the same fact.
2. **Two functions read a compound.** Neither trusts the `id` alone.
   - `SavedBlockEntity::read_placed` reads the compound of a block that world generation places. The
     block gives the type, and the function overwrites the `id`.
   - `SavedBlockEntity::read_in_column` reads the compound of a save. An `id` that does not agree with
     the block gives a kept entry, because the owner of the save can still repair it.
3. **A kept entry leaves with its block.** The system that writes another block to the position also
   removes the kept entry. A save in the same tick thus cannot hold the new block with the old entry.
   Another state of the same block does not remove the entry.

## Options that were rejected

- **The registry report.** It names the 49 types, but not their blocks.
- **The census in the fixture `template_placement.bin`.** It is test data. It also has no row for
  `minecraft:moving_piston`, which creates no block entity from its state alone. The dumper of the
  block definitions asks the game which type accepts that block. A test compares the definitions with
  the census.
- **A file with the block set of each type.** It is a second file to join with the definitions and to
  keep consistent with them.
- **A lookup of the type by the name of the block.** It works only where the two names are equal. In
  the block definitions, 191 blocks have a block entity, and 41 of them have the name of their type.
- **A later system that removes kept entries.** It read the messages about changed blocks. A block
  write after that system and before the save left the old entry in the save.

## Limit

Neither a data pack nor a plugin can add a block today, because the set of blocks is generated code.
When that changes, the definition of the new block carries the type.

## What reopens this decision

- One block state can have block entities of more than one type.
- A block gets its block entity type from something other than its state.
