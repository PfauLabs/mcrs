# Capture of `template_placement.bin`

The file holds what the placement of a structure template writes. The test
`it/structure/template_parity.rs` reads it. It builds each processor chain, places each case
into a box region with the same floor, and compares the written blocks, the block entities
and the state of the placement random. It also pins the three censuses at the start of the
file.

## Recapture

```sh
cargo run -p mcrs_minecraft_update -- recapture template_placement
```

The task `dumpTemplatePlacement` of `tools/vanilla-oracle` writes the file. No server or
client starts. The level is a stub with a flat floor and the blocks that the placement writes.
The stub seed is 0x5EED. A run is deterministic. The run log must hold no `Serialization
errors` line.

## Cases

A case has a kind, which is 0 for a template pool element, 1 for a template or fossil feature
and 2 for a ruined portal. A case has one or more placements, each with its own floor, seed
and random. A feature case sets the known-shape flag, so the neighbour shape pass does not
run. A portal case does the same.

Floor 0 is dirt up to y 63. Floor 1 is stone up to y 60 and water at 61 to 63. Floor 2 is
stone up to y 60 and lava at 61 to 63, and only portal cases use it. Air is above each floor.

| Kind | Cases | What they place |
| --- | --- | --- |
| 0 | 1383 | Every template pool element, once for each distinct key. |
| 1 | 8 | The desert well, the four sulfur spring sizes and two fossils, at 3 seeds each and 8 seeds for a fossil. |
| 2 | 78 | The 13 ruined portal templates in 6 setups, on 3 floors, 234 placements. |

The fixture holds 1469 cases, 3068 placements, 726757 written positions, 1693 distinct written
states and 3304 block entities. 85 placements carry the full list. The censuses hold 49 block
entity types, 190 entity blocks (33 of them loot-seeded) and 30206 block states that a
rotation or a mirror changes, over 587 blocks.

One template that the pack references does not ship. The case that places it writes nothing
and returns `placed` 0. Template entities are not spawned.

## Binary layout

Little-endian. `str` is a `u32` byte length, then UTF-8 bytes.

```
magic            8 bytes, ASCII "MCTMPLP2"
format_version   u32
world_version    u32   data version of the game
type_count       u32;  str * type_count   block entity type ids, registry order
block_count      u32;  repeated: block_id str, type_id str, loot_seeded u8
rot_palette      u32;  str * count        block state strings
rot_row_count    u32;  repeated: u32 * 6  palette indices of a state, then of its
                                          rotations by 90, 180 and 270 degrees, its
                                          left-right mirror and its front-back mirror
palette_count    u32;  str * palette_count  block state strings of the written positions
case_count       u32
repeated case_count times:
  kind           u8    0 pool, 1 feature, 2 portal
  template_key   str
  processors_key str
  projection     u8    0 rigid, 1 terrain_matching
  legacy         u8
  rotation       u8
  liquid         u8    0 apply waterlogging, 1 ignore waterlogging
  mirror         u8
  pivot, position, reference   i32 * 3 each
  has_clip       u8;  if 1: min i32 * 3, max i32 * 3
  placement_count u32
  repeated placement_count times:
    floor          u8
    seed           i64
    template_drawn str    feature cases only
    rotation_drawn u8     feature cases only
    pos            i32 * 3   feature origin
    placed         u8
    count          u32   positions written, first-write order, final state
    hash           u64   FNV-1a 64 over (i32 x, i32 y, i32 z, u32 palette index)
    full           u8;  if 1: (i32 x, i32 y, i32 z, u32 palette index) * count
    block_entity_count u32
    repeated: pos i32 * 3, type_id str, len u32, nbt len bytes
    rng_lo, rng_hi i64   the next two longs of the random after the placement
```

The file ends after the last case. A row of the rotation census exists only when a rotation
or a mirror changes the state.

## What the fixture does not pin

- Reads outside the column. The stub is flat, so a block or a rule reads the floor or a block
  of the same placement.
- The order of the pieces of one start. Each case places one element alone.
- Template entities. None is spawned.
- The neighbour shape pass of the features and of the ruined portal.
- The ruined portal steps after the placement: the netherrack spread, the drip columns, the
  vines and the leaves.
