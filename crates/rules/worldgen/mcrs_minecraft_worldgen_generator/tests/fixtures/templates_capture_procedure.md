# Capture of `templates.bin`

The file holds a manifest of every structure template of the data pack, and the full block
list of 33 chosen templates. The test `it/structure/template_manifests.rs` reads it. It
freezes the structure templates of the pack and compares the size, the palette count, the
section lengths, the palette entries and every jigsaw field of each template. For the 33
listed templates it also compares the ordered block list.

## Recapture

```sh
cargo run -p mcrs_minecraft_update -- recapture templates
```

The task `dumpTemplates` of `tools/vanilla-oracle` writes the file. No server or client starts.
The templates are the `.nbt` files of the data pack. A run is deterministic.

## Cases

The manifest holds 1511 templates: 20 with 8 palettes (the shipwrecks) and the others with 1.
It holds 4272 jigsaws, 526012 full blocks, 702550 other blocks and 6213 block entities.

A block of a palette belongs to one of three sections. A block with an NBT tag is a block
entity. A block without a tag is a full block when its collision shape is a full cube and its
shape is not dynamic. Every other block is an other block. The block list of a template holds
the full blocks, then the other blocks, then the block entities. Each section is sorted by
y, x and z.

The 33 listed templates hold 173 palettes and 114812 block records. They are the 20 shipwrecks,
the empty template, and 12 templates of the villages, the trial chambers, the bastion, the
ancient city, the pillager outpost, the abandoned camp, the trail ruins and the sulfur spring.
They cover large jigsaw lists, wide palettes, and blocks of dynamic shape.

## Binary layout

Little-endian. `str` is a `u32` byte length, then UTF-8 bytes.

```
magic            8 bytes, ASCII "MCTMPLT0"
format_version   u32
world_version    u32   data version of the game

dynamic_count    u32;  str * dynamic_count   ids of the blocks with a dynamic shape (23)
manifest_count   u32
repeated manifest_count times:
  id             str
  size           i32 * 3
  palette_count  u32
  repeated palette_count times:
    full_count, other_count, entity_count   u32 * 3
    entry_count  u32;  str * entry_count     block states of the file palette, file order
    jigsaw_count u32
    repeated jigsaw_count times:
      pos          i32 * 3
      state        str
      front, top, joint, name, pool, target   str * 6
      placement_priority, selection_priority  i32 * 2
      final_state_raw   str   the string of the file
      final_state       str   the parsed state, or "" when the parse fails
listed_count     u32
repeated listed_count times:
  id             str
  palette_count  u32
  repeated palette_count times:
    state_count  u32;  str * state_count     block states
    block_count  u32;  (i32 x, i32 y, i32 z, u32 state index) * block_count
    nbt_bits     ceil(block_count / 8) bytes; bit i is set when block i has an NBT tag
```

The file ends after the last listed template.

## What the fixture does not pin

- The dynamic shape as an ordering input. The dynamic blocks of the pack have no full
  collision shape, so they are in the other section for both reasons.
- Text after the closing bracket of a `final_state`. No template has any.
- The data fixer. Each file is already at the data version of the game.
