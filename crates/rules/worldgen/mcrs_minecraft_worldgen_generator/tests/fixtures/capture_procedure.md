# Capture of `beta_surface_corpus.json`

The file holds the Beta-era terrain of 8192 block columns at seed 12345. The test
`it/beta/beta_surface_capture.rs` reads it.

## Layout

The file is JSON with these keys:

- `seed`: the world seed, 12345.
- `byte_layout`, `biome_id_map`, `near_origin_region`, `supplemental_region`: text that
  describes the file. The test does not read them.
- `columns`: a list of 8192 objects.

A column object has these fields:

| Field | Type | Meaning |
| --- | --- | --- |
| `wx`, `wz` | i32 | Block coordinates of the column. |
| `biome_id` | u8 | Biome id, from the map below. |
| `pre_cave` | base64 | 128 bytes of block ids, Y 0 first, before the caves are carved. |
| `post_cave` | base64 | The same column after the caves are carved. |

The biome ids are 0 Rainforest, 1 Swampland, 2 Seasonal Forest, 3 Forest, 4 Savanna,
5 Shrubland, 6 Taiga, 7 Desert, 8 Plains, 9 Ice Desert and 10 Tundra.

The block ids are 0 air, 1 stone, 2 grass, 3 dirt, 7 bedrock, 9 water, 10 lava, 12 sand,
13 gravel, 24 sandstone and 79 ice.

## Regions

- Near the origin: chunks -2 to 1 on each axis, 4096 columns. The biomes are Savanna and
  Desert. 3047 columns have a sand or sandstone surface.
- Cold biome: chunks 37 to 40 in X and -44 to -41 in Z, 4096 columns. 843 columns are
  Tundra. No Tundra column exists near the origin at this seed.

## Recapture

No tool of this repository writes the file. A harness outside the repository wrote it from a
Beta-era server. The harness ran the noise, biome, surface and cave stages for each chunk
and recorded the block ids before and after the caves. Run it with seed 12345 over the two
regions above and convert the output to the layout above.
