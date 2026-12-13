# Capture of `structure_layouts.bin`

The file holds the jigsaw layout of each jigsaw structure start. The test
`it/structure/structure_layouts.rs` reads it.

## Recapture

```sh
cargo run -p mcrs_minecraft_update -- recapture structure_layouts
```

The task `dumpJigsaw` of `tools/vanilla-oracle` writes the file. No server or client starts.
The data pack is the pack of the game jar. A second run writes a byte-identical file.

## Cases

The seeds are 1, 42, 12345, -7 and 0x7FFF_FFFF_0000_0001. Each seed runs in the overworld
and then in the nether. A structure is a jigsaw structure that a structure set places in the
dimension: 27 in the overworld and 1 in the nether. A structure has 16 case chunks. They are
the same chunks as in `structure_sites.bin`: the first 16 chunks of the expanding square
rings around (0, 0), up to radius 600, at which the placement of the structure set can start
a structure.

The fixture holds 2240 cases, 206 present starts, 28011 pieces and 55610 junctions. The
pieces hold 26038 `single`, 1751 `legacy`, 196 `feature` and 26 `list` elements. 26824
projections are rigid and 1187 are terrain matching.

A case is present when the structure site is valid and the biome check passes, as in
`structure_sites.bin`. The 80 cases of a structure are 5 seeds times 16 chunks. These
structures pin the most:

| Structure | Present | What it pins |
| --- | --- | --- |
| `trial_chambers` | 78 | The largest layouts, about 250 pieces each, with dimension padding. |
| `bastion_remnant` | 69 | The nether height range, rigid pieces only. |
| `pillager_outpost` | 16 | Legacy elements, list elements, the expansion hack, terrain-matching feature pieces. |
| `ancient_city` | 5 | The start jigsaw name, list elements, feature pieces. |
| `trail_ruins` | 7 | Terrain-matching children. |
| `village_*` | 13 | Legacy elements, feature pieces, terrain-matching streets. |
| `abandoned_camp_*` | 18 | The smallest layouts, 2 to 7 pieces. |

## Binary layout

Little-endian. `str` is a `u32` byte length, then UTF-8 bytes.

```
magic            8 bytes, ASCII "MCJIGSW0"
format_version   u32   1
world_version    u32   data version of the game

seed_count       u32   5
repeated seed_count times:
  seed           i64
  dim_count      u32   2
  repeated dim_count times, overworld then nether:
    dimension        str
    structure_count  u32   27 in the overworld, 1 in the nether
    repeated structure_count times:
      structure_id   str
      set_id         str   the structure set that places the structure
      case_count     u32   16
      repeated case_count times:
        chunk_x, chunk_z   i32 * 2
        present        u8    1 when the structure generates a valid start
        if present == 1:
          start_box      i32 * 6   min x y z, max x y z of the start
          piece_count    u32
          repeated piece_count times, in placement order:
            element            str   see below
            projection         u8    0 rigid, 1 terrain_matching
            x, y, z            i32 * 3   position of the piece
            rotation           u8    0 none, 1 clockwise 90, 2 clockwise 180,
                                     3 counterclockwise 90
            piece_box          i32 * 6
            ground_level_delta i32
            junction_count     u32
            repeated junction_count times, in insertion order:
              source_x, source_ground_y, source_z, delta_y   i32 * 4
              dest_projection  u8    0 rigid, 1 terrain_matching
```

The file ends after the last case. The start box is the union of the piece boxes, grown by
12 on every axis when the structure adapts to the terrain. The centre piece comes first.
Each accepted child then appends to the list. A child adds one junction to its source piece
and one to itself.

## Element string

| Element | Rendering |
| --- | --- |
| Single template | `single:<template id>` |
| Legacy template | `legacy:<template id>` |
| Placed feature | `feature:<placed feature id>` |
| List | `list[` and the inner elements, joined by `,` and `]` |
| Empty | `empty` |
