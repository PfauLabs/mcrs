# Capture of `structure_pieces.bin`

The file holds the saved pieces of fresh structure starts. The test
`it/structure/structure_pieces.rs` reads it. It builds the same start and compares the start
box, the piece count and the NBT of each piece, with the keys sorted.

## Recapture

```sh
cargo run -p mcrs_minecraft_update -- recapture structure_pieces
```

The task `dumpStructurePieces` of `tools/vanilla-oracle` writes the file. No server or client
starts. Nothing is placed, so each placement flag has its construction value and each height
read at placement is unset. A run is deterministic.

## Cases

Seeds, dimensions and case chunks are the ones of `structure_sites.bin`. The dimensions are
the overworld, the nether and the end. For each structure that a set places in the dimension:

- A non-jigsaw structure gets the 16 case chunks of `structure_sites.bin`, present or not.
- A jigsaw structure gets its first present case over all seeds, and no case when no seed has
  one. The layouts are pinned by `structure_layouts.bin`.
- The desert pyramid, the buried treasure, the jungle pyramid, the end city and the mansion
  get 2 more present cases for each seed and dimension. The walk of the case chunks goes on
  past the first 16 until it finds them or reaches its radius cap.

The fixture holds 1987 cases, 592 present and 40911 pieces. The stronghold has 12284 pieces,
the mineshaft 10268, the nether fortress 9182 and the mansion 6528. Every other type has
fewer than 600 pieces. The monument writes one piece, because its rooms are not saved.

## Binary layout

Little-endian. `str` is a `u32` byte length, then UTF-8 bytes.

```
magic            8 bytes, ASCII "MCSTRPC0"
format_version   u32   1
world_version    u32   data version of the game

case_count       u32
repeated case_count times, seeds outer, dimensions middle, structures inner:
  seed           i64
  dimension      str
  structure_id   str
  chunk_x, chunk_z   i32 * 2
  present        u8    1 when the structure generates a valid start
  if present == 1:
    start_box    i32 * 6   min x y z, max x y z
    piece_count  u32
    repeated piece_count times, in placement order:
      len        u32
      nbt        len bytes   the piece tag: uncompressed, named (TAG_Compound, "", payload)
```

The file ends after the last case. A piece tag has the keys `id`, `BB` (six ints), `O` (the
orientation, or -1 when the piece has none) and `GD`, then the keys of its type.

## Fields the test drops

The game fills in some fields at placement. This build fixes them at layout. A fresh start
holds their unset values, so the test drops them on both sides:

| Piece `id` | Dropped keys |
| --- | --- |
| `minecraft:tedp`, `minecraft:tejp`, `minecraft:tesh` | `HPos` |
| `minecraft:shipwreck` | `TPY`, `height_adjusted` |
| `minecraft:iglu` | `TPY` |

The test compares the placement flags as written.

## What the fixture does not pin

- Structures of the end other than the end city.
- What a piece writes when placed. `structure_geometry.bin` pins that.
- The load of a saved piece. The codec round-trip test pins that.
