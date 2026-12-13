# Capture of `tree_geometry.bin`

The file holds the blocks that each tree feature writes. The test
`it/tree_geometry_parity.rs` reads it. For each case it compares the result, every written
position and state in first-write order, and the two longs that the random source yields
afterwards. The longs pin the number of draws.

## Recapture

```sh
cargo run -p mcrs_minecraft_update -- recapture tree_geometry
```

The task `dumpTrees` of `tools/vanilla-oracle` writes the file. No server or client starts.
A run is deterministic.

## Cases

The cases are all 45 tree features of the data pack at the seeds 42, 1, 7 and 12345. The
origin is (0, 64, 0). That gives 180 cases. The test covers 19 of the 45 features. The others
write blocks that its block table does not model.

Each feature is the value that a data pack carries: the capture encodes it to JSON and parses
it back. The level is a stub with these rules:

- A block is air outside y -64 to 319. Else it is the last block written there. Else it is
  dirt up to y 63 and air above.
- The sea level is 64.
- The height of a column is the first opaque block below the top, over the live blocks. A
  feature that must stand on the ground sees the tree it grew.
- The random of the level is a separate source. It is not the random of the feature.
- Block entities exist for the blocks that have one. A decorator draws from them.
- Scheduled ticks are counted and dropped. Writes are not clipped to a chunk region.
- Block tags are the tags of the data pack.

## Binary layout

Little-endian. `str` is a `u32` byte length, then UTF-8 bytes.

```
magic            8 bytes, ASCII "MCTREEG0"
format_version   u32
world_version    u32   data version of the game

case_count       u32   180
repeated case_count times:
  feature        str
  seed           i64
  origin         i32 * 3
  result         i32   non-zero when the feature places
  rng_lo, rng_hi i64   the next two longs of the random after the placement
  state_count    u32;  str * state_count     block state strings
  block_count    u32;  (i32 x, i32 y, i32 z, u32 state index) * block_count   first-write order
```

The file ends after the last case.

## What the fixture does not pin

The order of two sets decides these results, so the test does not compare them:

- The `distance` property of a leaf. A position that two distances queue is written twice,
  and the last write wins. The test compares the block and every other property.
- The place of a beehive on a branching tree whose logs share one y. The feature
  `cherry_bees_005` is not in the test for that reason. Every straight-trunk bee feature is.
