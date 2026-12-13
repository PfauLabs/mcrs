# Capture of `structure_sites.bin`

The file holds where each structure site is, the base heights of the generator and the
structure set draws. The tests `it/structure/structure_sites.rs` and
`it/structure/structure_index.rs` read it.

## Recapture

```sh
cargo run -p mcrs_minecraft_update -- recapture structure_placement
```

The task `dumpPlacement` of `tools/vanilla-oracle` writes this file and `structure_cells.bin`.
No server or client starts. The data pack is the pack of the game jar. A run is deterministic.

## Cases

The seeds are 1, 42, 12345, -7 and 0x7FFF_FFFF_0000_0001. The dimensions are the overworld
(height range -64 to 320) and the nether (0 to 256). Each seed holds these records:

- 128 stronghold ring positions.
- 28 jigsaw structures with 16 case chunks each, 27 in the overworld and 1 in the nether.
- 64 height probes in each dimension.
- 21 non-jigsaw structures (18 overworld, 3 nether) with 16 case chunks each. The mineshaft
  is not in this list.
- 21 structure sets (18 overworld, 3 nether) with 16 draws each.

The case chunks of a structure are the first 16 chunks at which the placement of its set can
start a structure. The search walks the perimeter of the square rings around (0, 0), up to
radius 600, with x ascending and then z ascending. A height probe i is at x = i * 37 - 1000
and z = i * 53 - 700.

Over the 5 seeds, 1680 non-jigsaw cases hold 866 present sites and 447 sites with a valid
biome. The set draws hold 1600 cases, 582 of them selected. The mineshaft set is in the file
but the test skips it.

## Binary layout

Little-endian. `str` is a `u32` byte length, then UTF-8 bytes.

```
magic            8 bytes, ASCII "MCSITES1"
format_version   u32   1
world_version    u32   data version of the game

seed_count       u32   5
repeated seed_count times:
  seed           i64
  ring_set_count u32   1
  repeated: set_id str ("minecraft:strongholds"), position_count u32 (128),
            positions (i32 chunk_x, i32 chunk_z) * position_count
  dim_count      u32   2, overworld then nether
  repeated dim_count times:                            jigsaw structures
    dimension        str
    structure_count  u32
    repeated structure_count times, a structure record:
      structure_id   str
      set_id         str   the set that places the structure
      case_count     u32   16
      repeated case_count times:
        chunk_x, chunk_z   i32 * 2
        site_present   u8    1 when the structure yields a site at the chunk
        if site_present == 1:
          x, y, z        i32 * 3   position of the site
          biome_ok       u8        1 when the biome at the site admits the structure
  dim_count      u32   2
  repeated dim_count times:                            height probes
    dimension      str
    probe_count    u32   64
    repeated:  x i32, z i32, world_surface_wg i32, ocean_floor_wg i32
  dim_count      u32   2
  repeated dim_count times:                            non-jigsaw structures
    dimension, structure_count (18 or 3), structure records as above
  dim_count      u32   2
  repeated dim_count times:                            set draws
    dimension      str
    set_count      u32   18 or 3
    repeated set_count times:
      set_id         str
      case_count     u32   16
      repeated case_count times:
        chunk_x, chunk_z   i32 * 2
        selected       str   id of the selected structure, "" when every entry is refused
```

The file ends after the last draw of the last seed.

A site is absent when the biome column test refuses the chunk. A structure with a heightmap
projected start, such as a village or the trail ruins, loses most of its chunks that way.
The mansion and the end city use the lowest corner of a 5 by 5 box. The monument reads the
biomes in a 29 block cube at sea level.
