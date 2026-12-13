# Capture of `structure_cells.bin`

The file holds the potential structure chunk of each source chunk of two chunk squares, for
each random-spread structure set. The test `it/structure_placement_parity.rs` reads it. It
also compares whether the full placement test holds at each chunk. The full placement test is
the cell test, the frequency reduction and the exclusion zone.

## Recapture

```sh
cargo run -p mcrs_minecraft_update -- recapture structure_placement
```

The task `dumpPlacement` of `tools/vanilla-oracle` writes this file and `structure_sites.bin`.
No server or client starts. The data pack is the pack of the game jar, with every tag bound.
A run is deterministic.

## Cases

The seeds are 1, 42, 12345, -7 and 0x7FFF_FFFF_0000_0001. The dimensions are the overworld,
the nether and the end. A set is live when the dimension places it. The fixture holds 17
random-spread sets in the overworld, 3 in the nether and 1 in the end. Each set has two grids:
49 by 49 chunks from (-24, -24), and 25 by 25 chunks from (2000, 2000). The second grid pins
the wrapping i32 arithmetic of the salted seed far from the origin.

The fixture holds 5 seeds, 21 sets and 3026 chunks for each set, so 317730 chunk records.
The count of structure chunks per set runs from 0 (the woodland mansion at some seeds) to
about 790 (the nether fossils, with spacing 2 and separation 1). The end city, the ocean
monument and the woodland mansion spread with a triangular draw. Every other set spreads
linearly.

## Binary layout

Little-endian. `str` is a `u32` byte length, then UTF-8 bytes.

```
magic            8 bytes, ASCII "MCPLACE0"
format_version   u32   1
world_version    u32   data version of the game

seed_count       u32   5
repeated seed_count times:
  seed           i64
  dim_count      u32   3, overworld then nether then end
  repeated dim_count times:
    dimension    str
    set_count    u32   17, 3 or 1, registry order
    repeated set_count times:
      set_id       str
      spacing      i32
      separation   i32
      grid_count   u32   2
      repeated grid_count times:
        x0, z0, side   i32 * 3   the grid covers the chunks [x0, x0 + side) by [z0, z0 + side)
        repeated side * side times, z outer ascending, x inner ascending:
          potential_x, potential_z   i32 * 2   potential structure chunk of the cell
          is_structure   u8    1 when the full placement test holds at the chunk
```

The file ends after the last grid of the last set.
