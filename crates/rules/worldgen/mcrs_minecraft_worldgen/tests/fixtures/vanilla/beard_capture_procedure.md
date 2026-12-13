# Capture of `beard.bin`

The file holds the terrain adaptation density of synthetic structure pieces. The test
`it/beard_parity.rs` reads it. It compares the kernel table and every sampled value bit for
bit.

## Recapture

```sh
cargo run -p mcrs_minecraft_update -- recapture beard
```

The task `dumpBeard` of `tools/vanilla-oracle` writes the file. No server, client, registry
or world is involved. Every case is synthetic. A run is deterministic.

## Cases

The affected box of a case is the union of all rigid boxes and of the one-block box at the
source of each junction, grown by 24 on every axis. A chunk volume is 16 by 384 by 16 values
at (chunk x * 16, -64, chunk z * 16) with step 1 by 1 by 1, so 98304 values. A lattice volume
is 5 by 49 by 5 values at the same origin with step 4 by 8 by 4, so 1225 values.

| # | Name | Volume | Inputs |
| --- | --- | --- | --- |
| 1 to 5 | `adjustment_none`, `adjustment_bury`, `adjustment_beard_thin`, `adjustment_beard_box`, `adjustment_encapsulate` | chunk (0, 0) | One rigid box of each adjustment. Each box crosses a horizontal chunk edge. Case 2 is clipped by the volume top and case 5 by the volume bottom. |
| 6 | `junctions_only` | chunk (0, 0) | Four junctions, two rigid and two terrain matching. |
| 7 | `village` | chunk (2, 1) | 7 rigid boxes and 7 junctions that overlap each other and the chunk edges. |
| 8 | `affected_box_misses` | chunk (0, 0) | A rigid box and a junction whose affected box does not touch the volume. |
| 9 | `empty` | chunk (0, 0) | No rigid box, no junction and no affected box. |
| 10 | `stepped_lattice` | lattice (1, 0) | One rigid box and one junction. |
| 11 | `negative_chunk` | chunk (-3, -2) | Two rigid boxes and two junctions. |
| 12 | `negative_stepped_lattice` | lattice (-3, -2) | The inputs of case 11. |

Cases 1, 8 and 9 sample to zero everywhere. The lattice loops can visit a row below the
affected box. The value there is 0, because no contribution reaches further than 12 blocks.

## Binary layout

Little-endian. `str` is a `u32` byte length, then UTF-8 bytes.

```
magic            8 bytes, ASCII "MCBEARD0"
format_version   u32   1
world_version    u32   data version of the game

kernel_len       u32   13824
kernel           f32 * kernel_len

case_count       u32   12
repeated case_count times:
  name             str
  rigid_count      u32
  repeated rigid_count times:
    box            i32 * 6   min x y z, max x y z
    adjustment     u8        0 none, 1 bury, 2 beard_thin, 3 beard_box, 4 encapsulate
    ground_delta   i32
  junction_count   u32
  repeated junction_count times:
    source_x, source_ground_y, source_z, delta_y   i32 * 4
    dest_projection  u8      0 rigid, 1 terrain_matching
  has_affected_box u8
  if has_affected_box == 1: affected_box   i32 * 6
  volume_min       i32 * 3
  volume_size      i32 * 3
  volume_step      i32 * 3
  values           f32 * (size x * size y * size z)
```

The file ends after the last case. The value at index `y + (x + z * size_x) * size_y` is at
the block `volume_min + (x, y, z) * volume_step`. The junction projection does not change a
value. The file keeps it so the input round-trips.

## Kernel

For x, y and z in 0 to 23, the entry `kernel[z * 576 + x * 24 + y]` is the f32 of
`exp(-(dx^2 + (dy + 0.5)^2 + dz^2) / 16)`, with dx = x - 12, dy = y - 12 and dz = z - 12. The
capture computes it in f64 with the power function of e, not with the exponential function.
The two can differ in the last bit.
