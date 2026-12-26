# RFD 81: Biome tint in the mesher

- Authors: andreypfau
- State: published
- Labels: client, render, mesh

This RFD states where the client computes the biome tint of a block and how the colour goes to the
GPU. Read it before you change the face record, the model vertex, the face arena or the blend.
`docs/spec/biome-tint.md` states the colours themselves.

## Terms

- **Tint**: the colour that multiplies the texture of a block, such as grass or water.
- **Palette**: the distinct tint colours of the cube faces and fluid faces of one section.
- **Face arena**: the GPU buffer that holds the face records of all sections.

## Problem

The client kept one tint for each column of blocks, in a texture in world space. The biome came
from the highest section with blocks at the arrival of the column. This shape had four defects:

- A biome that changes with the height had no effect.
- The tint depended on blocks, but the tint of the game depends only on biomes. Each block edit
  could make the tint wrong, and a correction needed its own queue, tasks and invalidation.
- The border between two biomes was hard, because no blend existed.
- The texture was a window that repeats, so its size limited the render distance.

## Determinations

1. **The mesher computes the tint.** It reads the biomes through `BiomeVolume`, at the position of
   the block. The colour is a part of the mesh, so the mesh is the only place that can be stale.
2. **A block edit has no tint work.** A change of the biomes, of the colour table or of the radius
   makes meshes stale through the set that light and block changes already use.
3. **A model quad carries its colour.** Each of its four vertices had the same six bits for a tint
   index. Now each vertex holds six bits of the 24-bit colour. The record does not grow, and a
   model needs no palette.
4. **A cube face or a fluid face carries an index of 14 bits.** Index 0 is white. A compile-time
   assertion bounds the palette by the width of the index.
5. **The palette is directly before the faces of its section.** Colour `index` is at the word
   `face_base * FACE_WORDS - index` of the face arena. The palette and the faces are one block of
   the arena, so they are uploaded and freed together. The section descriptor does not grow.
6. **The blend is lazy and separable.** The mesher computes a layer of 16 × 16 colours when the
   first block at that height asks for it, with a sum that slides along each axis. A section in one
   biome, with neighbours in the same biome, takes the colour from the table.

## Cost

One surface section, release build, radius 2:

| Section | Before the blend | With the blend |
|---|---|---|
| One biome | 90 µs | 90 to 93 µs |
| Border of two biomes | 90 µs | 102 to 104 µs |

The arena rounds a block up to a power of two. A section with 256 faces and a palette takes a block
of 512 faces, which is 3 KB more. This occurs on flat ground. The tint texture of 4 MiB is gone.

## Options that were rejected

- **A tint again when a section gets its first block.** The tint of the column still depends on
  blocks, and the removal of the block needs one more event.
- **The biome at the top of the column.** A saved world can lack its upper sections, and the server
  then fills them with a default biome. The ground would take the colour of that biome.
- **A palette for models too.** A section with only models has no block in the face arena, and the
  vertex stage would read the faces.
- **A base of the palette in the section descriptor.** It adds a word for each section and gives no
  more than determination 5.

The issue "Decision: biome tint is a per-section colour palette computed by the mesher and applied to
albedo" (#400) rejects a volume texture, a blend in the shader and a tint texture that the CPU
averages. These reasons stay valid. This RFD replaces its section on the record layout.

## Relation to other RFDs

RFD 33 lists the module `column_tints`, and RFD 35 gives the tint map to the crate
`render_sprites`. This RFD supersedes both items: neither exists.
