# Capture of `structure_geometry.bin`

The file holds what each chunk of a structure start writes over a flat world. The test
`it/structure/structure_geometry.rs` reads it.

## Recapture

```sh
cargo run -p mcrs_minecraft_update -- recapture structure_geometry
```

The task `dumpStructureGeometry` of `tools/vanilla-oracle` writes the file. No server or client
starts. A run is deterministic, except for the order of the `attributes` list inside the
entities of the igloo and the ocean ruin. A test that compares entity NBT sorts that list.

## Setup

The world is flat. A base is a list of layers from the dimension floor up to y 63, and air
above. The base depends on the structure type:

| Base | u8 | Layers |
| --- | --- | --- |
| dry | 0 | stone to y 60, dirt at 61 and 62, grass block at 63 |
| water | 1 | stone to y 30, gravel at 31 to 40, water at 41 to 62 |
| cave | 2 | stone to y 63, with air at 33 to 40 |

The water base serves the ocean ruin, the monument, the buried treasure, the ocean shipwreck
and a ruined portal that is always on the ocean floor. The cave base serves the nether fossil
and the mineshaft. The dry base serves every other type.

## Cases

A case is one structure at one start chunk. The structures are every non-jigsaw structure
in registry order, and the trail ruins. The start chunks are (0, 0), (7, -3) and (-12, 25).
The seed is 0x5EED. The dimension is the first one that places the structure. The biome is
the first biome of the structure. The placement set is not consulted.

The start is placed chunk by chunk over its bounding box, x ascending and then z ascending.
One level holds the whole start, so a chunk sees what earlier chunks wrote.

Each chunk has two generators. Both are a worldgen random over a Xoroshiro source.

- The placement stream takes the stream seed of the layout below.
- The generator of the level takes the two seed words (seed, packed chunk position). The packed
  position holds x in the low 32 bits and z in the high 32 bits.

These seed words are an input of the harness. They are not the start state that the game gives
the generator of the level (`docs/spec/structure-placement.md`, STP-RND-003).

The test makes the second generator itself. It replays the mobs of each chunk with it, in
arrival order. The harness does not store its state.

The fixture holds 75 cases, 75 of them present, 1751 placed chunks, 818809 written positions,
740 palette states and 48 full lists: every 50th placed chunk, and the 12 chunks of the desert
pyramid. It holds 632 block entities and 152 entities, 96 of them mobs.

## Binary layout

Little-endian. `str` is a `u32` byte length, then UTF-8 bytes.

```
magic            8 bytes, ASCII "MCSTRGE0"
format_version   u32   1
world_version    u32   data version of the game

palette_count    u32
palette          str * palette_count   block state strings, first-use order

case_count       u32
repeated case_count times:
  structure_id   str
  dimension      str
  biome          str
  base           u8    0 dry, 1 water, 2 cave
  seed           i64
  chunk_x        i32   start chunk
  chunk_z        i32
  present        u8    1 when the structure generates a valid start
  if present == 1:
    start_box      i32 * 6   bounding box of the start
    piece_count    u32
    step           u8    generation step of the structure
    index          u32   index of the structure inside its step, registry order
    placed_count   u32   chunks of start_box
    repeated placed_count times:
      chunk_x, chunk_z   i32 * 2
      stream_seed  i64   decoration seed + index + 10000 * step
      count        u32   positions this chunk writes
      hash         u64   FNV-1a 64 over (i32 x, i32 y, i32 z, u32 palette index)
                         of each written entry; the first write fixes the order
                         and the last write fixes the state
      full         u8    1 when the running placed-chunk index % 50 == 0, and for
                         each chunk of a desert pyramid
      entries      (i32 x, i32 y, i32 z, u32 palette index) * count, when full
      block_entity_count  u32
      repeated, sorted by (x, y, z):
        x, y, z    i32 * 3
        type_id    str
        len        u32
        nbt        len bytes   full block entity tag
      entity_count  u32   in arrival order
      repeated:
        type_id    str
        len        u32
        nbt        len bytes   entity tag without the id
        data_len   u32
        data       data_len bytes   non-default entity data values, then byte 255
      rng_lo       i64   next long of the placement stream after the chunk
      rng_hi       i64   the next long after that
```

The file ends after the last placed chunk of the last case.

## What the fixture does not pin

- Heights of a real world. The floor is flat, so a piece that reads the terrain height sees
  the base.
- The neighbour shape pass and the post-processing marks.
- Entity fields that the capture masks, such as the yaw of a shulker or the attribute rolls
  of a drowned.
- The sand and sandstone of the pyramid cellar roof and stair wall. The game draws them from
  the generator of the level. mcrs draws them from its own generator, and the test cannot give
  that generator to the painter. The test accepts either block at these positions.
- The nether fossil ghast. The branch that writes it needs an air cell on the fossil floor,
  and the flat base has none.
