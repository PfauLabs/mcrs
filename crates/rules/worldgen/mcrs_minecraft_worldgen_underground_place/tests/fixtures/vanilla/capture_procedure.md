# Capture of `ore_vein.bin`

The file holds the blocks that an ore vein writes. The test `it/ore_vein_parity.rs` reads it.
For each case it compares the result, every written position and state in write order, and
the two longs that the random source yields afterwards. The longs pin the number of draws.

## Recapture

```sh
cargo run -p mcrs_minecraft_update -- recapture ore_vein
```

The task `dumpOreVeins` of `tools/vanilla-oracle` writes the file. No server or client starts.
A run is deterministic. The file is written only after every case ran.

## Cases

The world of a case is stone from y -64 to 319 and air elsewhere. The height of every column
is 320, so the probe always succeeds. Lighting, block entities and neighbour updates are not
part of it. The air above and below the build height is the only air that a vein sees. The
four horizontal neighbours of the air probe are not covered, because no horizontal neighbour
is air.

The fixture holds 21 cases:

| Case | What it covers |
| --- | --- |
| `size0`, `size1`, `size9`, `size17`, `size33`, `size64` | The size range, with the empty vein. |
| `size12_always_true`, `size20_random_match` | The other rule tests. The random match draws only after its block matches. |
| `size8_discard_half` | The fractional air-exposure draw. |
| `size16_two_targets` | A first target that never matches. |
| `size24_clipped_at_top`, `size24_clipped_at_bottom` | The build-height clips. |
| `size32_sin_index`, `size64_sin_index_a`, `size64_sin_index_b` | Seeds where the sine index of the game and the float index of Beta differ by one entry and move a block. |
| `size18_sin_table`, `size30_sin_table` | Seeds where the sine table and a real sine differ enough to move a block. |
| `ceiling_always_true`, `floor_always_true` | A target that matches everything at a build-height boundary. |
| `ceiling_discard_half` | Candidates next to the void above y 320. |
| `two_matching_targets` | Two targets that both match. |

## Binary layout

Little-endian. `str` is a `u32` byte length, then UTF-8 bytes.

```
magic            8 bytes, ASCII "MCOREVN0"
format_version   u32
world_version    u32   data version of the game

case_count       u32   21
repeated case_count times:
  name           str
  seed           i64
  origin         i32 * 3
  size           i32
  discard_chance f32
  target_count   u32
  repeated target_count times:
    kind         str   rule test id
    block        str
    probability  f32
    state        str   the state that the target writes
  result         i32   non-zero when the vein places
  rng_lo, rng_hi i64   the next two longs of the random after the placement
  state_count    u32;  str * state_count     block state strings
  block_count    u32;  (i32 x, i32 y, i32 z, u32 state index) * block_count   write order
```

The file ends after the last case.
